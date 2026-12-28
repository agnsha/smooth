//! What can be done with a paired Bluetooth device, and whether it has been done.
//! Windows has no request that connects just any device. Only the drivers for sound take one, and only a classic
//! link can be cut. Everything else connects when the device itself wants to.

/// The ways a device is linked to this computer.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Links {
    /// It has an output or a microphone, and whether one of them is there right now.
    pub sound: Option<bool>,
    pub classic: bool,
    pub low_energy: bool,
}
impl Links {
    /// A headset can keep a link for its battery or its app after its sound has gone. What counts is the sound.
    pub fn connected(self) -> bool {
        self.sound.unwrap_or(self.classic || self.low_energy)
    }
    /// What a button can do: `true` connects, `false` disconnects, `None` leaves it to the device.
    pub fn offer(self) -> Option<bool> {
        match self.sound {
            Some(on) => Some(!on),
            None => self.classic.then_some(false),
        }
    }
}

/// Somebody has pressed that button.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Attempt {
    pub on: bool,
    pub failed: bool,
}
impl Attempt {
    /// The drivers only say that they try, so the links tell how it went.
    pub fn done(self, l: Links) -> bool {
        l.offer() != Some(self.on)
    }
}

/// The address in the id of a paired device, such as `Bluetooth#Bluetooth00:1a:7d:da:71:13-94:db:56:a9:d5:f1`.
/// The first one is that of the radio.
pub fn address(id: &str) -> Option<u64> {
    let hex: String = id.rsplit_once('-')?.1.split(':').collect();
    (hex.len() == 12).then(|| u64::from_str_radix(&hex, 16).ok())?
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADSET: Links = Links { sound: Some(false), classic: false, low_energy: false };
    const MOUSE: Links = Links { sound: None, classic: false, low_energy: true };
    const GAMEPAD: Links = Links { sound: None, classic: true, low_energy: false };

    #[test]
    fn only_what_windows_can_do_is_offered() {
        assert_eq!(HEADSET.offer(), Some(true));
        assert_eq!(Links { sound: Some(true), classic: true, ..HEADSET }.offer(), Some(false));
        assert_eq!(GAMEPAD.offer(), Some(false));
        assert_eq!(Links { classic: false, ..GAMEPAD }.offer(), None);
        assert_eq!(MOUSE.offer(), None);
        assert_eq!(Links::default().offer(), None);
    }
    #[test]
    fn a_headset_that_keeps_another_link_is_not_connected() {
        let l = Links { classic: true, low_energy: true, ..HEADSET };
        assert!(!l.connected());
        assert_eq!(l.offer(), Some(true));
        assert!(MOUSE.connected() && GAMEPAD.connected());
        assert!(!Links::default().connected());
    }
    #[test]
    fn an_attempt_ends_when_the_links_have_changed() {
        let (on, off) = (Attempt { on: true, failed: false }, Attempt { on: false, failed: false });
        let playing = Links { sound: Some(true), classic: true, ..HEADSET };
        assert!(!on.done(HEADSET) && on.done(playing));
        assert!(!off.done(playing) && off.done(HEADSET));
        // Its other link stays, and could not be cut anyway.
        assert!(!off.done(GAMEPAD) && off.done(Links { classic: false, low_energy: true, ..GAMEPAD }));
    }
    #[test]
    fn addresses() {
        assert_eq!(address("Bluetooth#Bluetooth00:1a:7d:da:71:13-94:db:56:a9:d5:f1"), Some(0x94db56a9d5f1));
        assert_eq!(address("BluetoothLE#BluetoothLE00:1a:7d:da:71:13-c0:00:00:00:00:01"), Some(0xc00000000001));
        for wrong in ["", "Bluetooth", "Bluetooth#Bluetooth00:1a:7d:da:71:13", "a-b", "a-94:db:56:a9:d5", "a-94:db:56:a9:d5:zz"] {
            assert_eq!(address(wrong), None, "{wrong}");
        }
    }
}
