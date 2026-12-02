// Watches this computer for running short of memory, of disk where the home folder is, or of CPU.
// The sidebar warns while one is short, since many agents at once slow everything down.

use std::time::Duration;

use futures::channel::mpsc::UnboundedSender;
use hyprspace_proto::Event;
use hyprspace_proto::resources::Strain;
use sysinfo::{Disks, System};

const EVERY: Duration = Duration::from_secs(30);
const DISK_LOW: u64 = 5 << 30;
/// CPU is averaged over the 30 seconds between reads, so a short burst never counts.
const CPU_HIGH: f32 = 90.;

pub fn watch(tx: UnboundedSender<Event>) {
    std::thread::spawn(move || {
        let mut sys = System::new();
        let mut disks = Disks::new();
        let home = crate::util::home_dir();
        let mut last = Strain::default();
        // the first CPU read has nothing to measure against, and Windows reports nonsense for it
        let mut warm = false;
        loop {
            sys.refresh_memory();
            sys.refresh_cpu_usage();
            disks.refresh_list();
            let disk = disks
                .iter()
                .filter(|d| home.starts_with(d.mount_point()))
                .max_by_key(|d| d.mount_point().as_os_str().len())
                .map(|d| d.available_space());
            let now = strain(
                sys.total_memory(),
                sys.available_memory(),
                disk,
                if warm { sys.global_cpu_usage() } else { 0. },
            );
            warm = true;
            if now != last {
                if tx.unbounded_send(Event::Strain(now.clone())).is_err() {
                    return;
                }
                last = now;
            }
            std::thread::sleep(EVERY);
        }
    });
}

fn strain(total: u64, available: u64, disk: Option<u64>, cpu: f32) -> Strain {
    Strain {
        memory: (total > 0 && available < total / 10).then_some(available),
        disk: disk.filter(|&free| free < DISK_LOW),
        cpu: (cpu >= CPU_HIGH).then_some(cpu.round() as u8),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_runs_short_counts() {
        let gb = 1 << 30;
        assert_eq!(
            strain(32 * gb, 16 * gb, Some(100 * gb), 40.),
            Strain::default()
        );
        let s = strain(32 * gb, 2 * gb, Some(gb), 97.4);
        assert_eq!(s.memory, Some(2 * gb));
        assert_eq!(s.disk, Some(gb));
        assert_eq!(s.cpu, Some(97));
        // no disk found, and the first CPU read, which is always 0
        assert_eq!(strain(32 * gb, 16 * gb, None, 0.), Strain::default());
    }
}
