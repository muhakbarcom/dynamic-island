//! The battery as shown in the clock panel.
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Power {
    Charging,
    /// On the charger without charging, such as when full or held at a limit.
    Plugged,
    /// Minutes left, once Windows has an estimate.
    Draining(Option<u32>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Battery { pub percent: u8, pub power: Power }

impl Battery {
    /// None on a PC without a battery.
    pub fn read() -> Option<Battery> {
        let mut s = SYSTEM_POWER_STATUS::default();
        unsafe { GetSystemPowerStatus(&mut s) }.ok()?;
        Battery::from(&s)
    }

    fn from(s: &SYSTEM_POWER_STATUS) -> Option<Battery> {
        const CHARGING: u8 = 8;
        const NONE: u8 = 128;
        const UNKNOWN: u8 = 255;
        if s.BatteryFlag == UNKNOWN || s.BatteryFlag & NONE != 0 || s.BatteryLifePercent > 100 { return None; }
        let power = if s.BatteryFlag & CHARGING != 0 {
            Power::Charging
        } else if s.ACLineStatus == 1 {
            Power::Plugged
        } else {
            Power::Draining((s.BatteryLifeTime != u32::MAX).then_some(s.BatteryLifeTime / 60))
        };
        Some(Battery { percent: s.BatteryLifePercent, power })
    }

    pub fn is_low(&self) -> bool { self.percent <= 20 && matches!(self.power, Power::Draining(_)) }

    pub fn label(&self) -> String {
        match self.power {
            Power::Charging => "Charging".into(),
            Power::Plugged if self.percent == 100 => "Full".into(),
            Power::Plugged => "Plugged in".into(),
            Power::Draining(None) => "Battery".into(),
            Power::Draining(Some(m)) if m < 60 => format!("{m} min left"),
            Power::Draining(Some(m)) => format!("{} h {} m left", m / 60, m % 60),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(plugged: u8, flag: u8, percent: u8, seconds: u32) -> Option<Battery> {
        Battery::from(&SYSTEM_POWER_STATUS { ACLineStatus: plugged, BatteryFlag: flag, BatteryLifePercent: percent, BatteryLifeTime: seconds, ..Default::default() })
    }

    #[test]
    fn no_battery_or_unknown_shows_nothing() {
        assert_eq!(made(1, 128, 255, u32::MAX), None);
        assert_eq!(made(1, 255, 50, u32::MAX), None);
        assert_eq!(made(0, 0, 255, u32::MAX), None);
    }

    #[test]
    fn labels_say_what_the_battery_is_doing() {
        let label = |p, f, n, s| made(p, f, n, s).unwrap().label();
        assert_eq!(label(1, 8, 60, u32::MAX), "Charging");
        assert_eq!(label(1, 1, 80, u32::MAX), "Plugged in");
        assert_eq!(label(1, 1, 100, u32::MAX), "Full");
        assert_eq!(label(0, 0, 50, u32::MAX), "Battery");
        assert_eq!(label(0, 0, 50, 7830), "2 h 10 m left");
        assert_eq!(label(0, 2, 15, 1500), "25 min left");
    }

    #[test]
    fn low_only_when_off_the_charger() {
        assert!(made(0, 2, 20, u32::MAX).unwrap().is_low());
        assert!(!made(1, 8 | 2, 20, u32::MAX).unwrap().is_low());
        assert!(!made(0, 0, 21, u32::MAX).unwrap().is_low());
    }
}
