//! Tells the PC's own network cards from the virtual adapters that VPNs and virtual machines add.
//! A VPN brings its own DNS servers, so its adapter is not ZapBoost's to change.

/// A network adapter as Windows lists it.
#[derive(Debug, Clone, Default)]
pub struct Adapter {
    /// The name shown in Windows, such as "Wi-Fi".
    pub name: String,
    pub guid: String,
    index: u32,
    connected: bool,
    /// Windows' mark for real cards. VPN drivers declare their adapters virtual.
    hardware: bool,
    has_ipv4: bool,
    address: Vec<u8>,
}

#[derive(Debug, Default)]
pub struct Adapters {
    all: Vec<Adapter>,
    /// The adapter Internet traffic leaves through; `None` when offline.
    in_use: Option<u32>,
}

impl Adapters {
    /// The PC's own connected cards, the one in use first.
    pub fn own(&self) -> Vec<&Adapter> {
        let connected = || self.all.iter().filter(|a| a.connected && a.has_ipv4);
        let mut own: Vec<&Adapter> = connected().filter(|a| self.is_card(a)).collect();
        if own.is_empty() {
            // A few real cards lack the mark. A VPN needs a real connection to run over, so with
            // no other card connected, the adapter in use is the real one.
            own.extend(connected().filter(|a| self.in_use == Some(a.index)));
        }
        own.sort_by_key(|a| self.in_use != Some(a.index));
        own
    }

    /// The PC's own card that is online, also while a VPN runs over it. `None` when offline.
    pub fn active(&self) -> Option<&Adapter> {
        self.in_use?;
        self.own().into_iter().next()
    }

    /// Whether Internet traffic leaves through something other than the PC's own cards.
    pub fn vpn_in_use(&self) -> bool {
        self.in_use
            .is_some_and(|index| self.own().iter().all(|own| own.index != index))
    }

    /// Whether `name` belongs to a VPN or a virtual machine. False when it is off or missing.
    pub fn is_virtual(&self, name: &str) -> bool {
        self.all.iter().any(|a| {
            a.name == name && !self.is_card(a) && self.own().iter().all(|o| o.name != name)
        })
    }

    /// A Hyper-V switch can take the place of a card: the card then has no IPv4 settings of its
    /// own, and a virtual adapter with the same hardware address connects the PC instead.
    fn is_card(&self, adapter: &Adapter) -> bool {
        adapter.hardware
            || self.all.iter().any(|card| {
                card.hardware
                    && !card.has_ipv4
                    && !card.address.is_empty()
                    && card.address == adapter.address
            })
    }

    #[cfg(windows)]
    #[allow(unsafe_code)]
    pub fn read() -> Self {
        use windows_sys::Win32::Foundation::NO_ERROR;
        use windows_sys::Win32::NetworkManagement::IpHelper::{
            FreeMibTable, GetBestInterface, GetIfTable2, GetIpInterfaceEntry, MIB_IF_ROW2,
            MIB_IF_TABLE2, MIB_IPINTERFACE_ROW,
        };
        use windows_sys::Win32::NetworkManagement::Ndis::{IfOperStatusUp, NET_IF_ADMIN_STATUS_UP};
        use windows_sys::Win32::Networking::WinSock::AF_INET;

        /// First bit of `InterfaceAndOperStatusFlags`.
        const HARDWARE_INTERFACE: u8 = 1;
        /// Any public address will do; nothing is sent to it.
        const INTERNET: [u8; 4] = [1, 1, 1, 1];

        let describe = |row: &MIB_IF_ROW2| {
            // SAFETY: the structure holds only numbers and arrays of them, for which zero is valid.
            let mut ipv4: MIB_IPINTERFACE_ROW = unsafe { std::mem::zeroed() };
            ipv4.Family = AF_INET;
            ipv4.InterfaceLuid = row.InterfaceLuid;
            // SAFETY: `ipv4` is a valid structure that names the interface to look up.
            let has_ipv4 = unsafe { GetIpInterfaceEntry(&mut ipv4) } == NO_ERROR;
            let length = row
                .PhysicalAddress
                .len()
                .min(row.PhysicalAddressLength as usize);
            Adapter {
                name: text(&row.Alias),
                guid: guid_text(&row.InterfaceGuid),
                index: row.InterfaceIndex,
                connected: row.OperStatus == IfOperStatusUp,
                hardware: row.InterfaceAndOperStatusFlags._bitfield & HARDWARE_INTERFACE != 0,
                has_ipv4,
                address: row.PhysicalAddress[..length].to_vec(),
            }
        };

        let mut all = Vec::new();
        let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        // SAFETY: on success Windows points `table` at a list it allocated. The list holds
        // `NumEntries` rows from `Table` on and is freed once they have been read.
        unsafe {
            if GetIfTable2(&mut table) == NO_ERROR && !table.is_null() {
                let first = std::ptr::addr_of!((*table).Table).cast::<MIB_IF_ROW2>();
                let rows = std::slice::from_raw_parts(first, (*table).NumEntries as usize);
                // Windows keeps no mark for an adapter that is switched off or missing, so nothing
                // can be said about it.
                let enabled = |row: &&MIB_IF_ROW2| row.AdminStatus == NET_IF_ADMIN_STATUS_UP;
                all.extend(rows.iter().filter(enabled).map(describe));
                FreeMibTable(table.cast());
            }
        }

        let mut index = 0;
        // SAFETY: `index` is a valid place for the answer. The address is in network byte order.
        let found = unsafe { GetBestInterface(u32::from_ne_bytes(INTERNET), &mut index) };
        Self {
            all,
            in_use: (found == NO_ERROR).then_some(index),
        }
    }

    #[cfg(not(windows))]
    pub fn read() -> Self {
        Self::default()
    }
}

/// Text that Windows ends with a zero.
#[cfg(windows)]
fn text(wide: &[u16]) -> String {
    let length = wide.iter().position(|c| *c == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..length])
}

/// The form used for registry keys, such as `{4D36E972-E325-11CE-BFC1-08002BE10318}`.
#[cfg(windows)]
fn guid_text(guid: &windows_sys::core::GUID) -> String {
    let [a, b, rest @ ..] = guid.data4;
    let rest: String = rest.iter().map(|byte| format!("{byte:02X}")).collect();
    format!(
        "{{{:08X}-{:04X}-{:04X}-{a:02X}{b:02X}-{rest}}}",
        guid.data1, guid.data2, guid.data3
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapter(name: &str, index: u32, hardware: bool) -> Adapter {
        Adapter {
            name: name.into(),
            index,
            hardware,
            connected: true,
            has_ipv4: true,
            address: vec![2, 0, 0, 0, 0, index as u8],
            ..Adapter::default()
        }
    }

    fn names(adapters: &Adapters) -> Vec<&str> {
        adapters.own().iter().map(|a| a.name.as_str()).collect()
    }

    #[test]
    fn leaves_vpn_adapters_out() {
        let mut ethernet = adapter("Ethernet", 1, true);
        ethernet.connected = false;
        let all = vec![
            ethernet,
            adapter("ProtonVPN", 2, false),
            adapter("Wi-Fi", 3, true),
        ];

        // All traffic goes through the VPN.
        let full = Adapters {
            all: all.clone(),
            in_use: Some(2),
        };
        assert_eq!(names(&full), ["Wi-Fi"]);
        assert!(full.vpn_in_use());
        assert_eq!(full.active().map(|a| a.name.as_str()), Some("Wi-Fi"));

        // Only the company's addresses do, or the adapter belongs to a virtual LAN such as Radmin.
        let split = Adapters {
            all: all.clone(),
            in_use: Some(3),
        };
        assert_eq!(names(&split), ["Wi-Fi"]);
        assert!(!split.vpn_in_use());

        let offline = Adapters { all, in_use: None };
        assert!(offline.active().is_none() && !offline.vpn_in_use());

        assert!(split.is_virtual("ProtonVPN"));
        assert!(
            !split.is_virtual("Ethernet"),
            "an unplugged card is still a card"
        );
        assert!(!split.is_virtual("Gone"));
    }

    #[test]
    fn puts_the_card_in_use_first() {
        let all = vec![adapter("Ethernet", 1, true), adapter("Wi-Fi", 2, true)];
        let adapters = Adapters {
            all,
            in_use: Some(2),
        };
        assert_eq!(names(&adapters), ["Wi-Fi", "Ethernet"]);
    }

    #[test]
    fn follows_a_card_behind_a_hyper_v_switch() {
        let mut card = adapter("Ethernet", 1, true);
        card.has_ipv4 = false;
        let mut switch = adapter("vEthernet (External)", 2, false);
        switch.address = card.address.clone();
        let all = vec![
            card,
            switch,
            adapter("vEthernet (Default Switch)", 3, false),
            adapter("ProtonVPN", 4, false),
        ];
        for (in_use, vpn) in [(2, false), (4, true)] {
            let adapters = Adapters {
                all: all.clone(),
                in_use: Some(in_use),
            };
            assert_eq!(names(&adapters), ["vEthernet (External)"]);
            assert_eq!(adapters.vpn_in_use(), vpn);
            assert!(!adapters.is_virtual("vEthernet (External)"));
            assert!(adapters.is_virtual("vEthernet (Default Switch)"));
        }
    }

    #[test]
    fn accepts_a_real_card_without_the_mark_when_it_is_the_only_one() {
        let all = vec![
            adapter("Mellanox", 1, false),
            adapter("VirtualBox", 2, false),
        ];
        let adapters = Adapters {
            all,
            in_use: Some(1),
        };
        assert_eq!(names(&adapters), ["Mellanox"]);
        assert!(!adapters.vpn_in_use());
        assert!(!adapters.is_virtual("Mellanox"));
        assert!(adapters.is_virtual("VirtualBox"));
    }

    #[cfg(windows)]
    #[test]
    fn reads_what_windows_lists() {
        let guid = windows_sys::core::GUID::from_u128(0x4d36e972_e325_11ce_bfc1_08002be10318);
        assert_eq!(guid_text(&guid), "{4D36E972-E325-11CE-BFC1-08002BE10318}");

        let adapters = Adapters::read();
        assert!(!adapters.all.is_empty());
        assert!(adapters.all.iter().all(|a| a.guid.len() == 38));
        // Online means some adapter carries the traffic, and it is either a card or a VPN.
        if adapters.in_use.is_some() {
            assert!(adapters.active().is_some() || adapters.vpn_in_use());
        }
    }
}
