#![forbid(unsafe_code)]
//! SigmaOS-msg-queues — SysV message queue inspection.
//!
//! Parses `ipcs -q` output and /proc/sysvipc/msg for queue
//! inventory, usage vs kernel limits, and orphan detection.

/// One SysV message queue.
#[derive(Debug, Clone, PartialEq)]
pub struct MsgQueue {
    pub key: u64,
    pub msqid: i32,
    pub owner_uid: u32,
    pub perms: u32,
    pub used_bytes: u64,
    pub messages: u64,
}

/// Parse `ipcs -q` output.
/// Format: key msqid owner perms used-bytes messages
pub fn parse_ipcs(text: &str) -> Vec<MsgQueue> {
    let mut out = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with("key") || t.starts_with('-') || t.starts_with("Message") {
            continue;
        }
        let f: Vec<&str> = t.split_whitespace().collect();
        if f.len() < 6 {
            continue;
        }
        let (Ok(key), Ok(msqid), Ok(bytes), Ok(msgs)) = (
            u64::from_str_radix(f[0].trim_start_matches("0x"), 16),
            f[1].parse::<i32>(),
            f[4].parse::<u64>(),
            f[5].parse::<u64>(),
        ) else {
            continue;
        };
        let Ok(perms) = u32::from_str_radix(f[3], 8) else {
            continue;
        };
        out.push(MsgQueue {
            key,
            msqid,
            owner_uid: 0,
            perms,
            used_bytes: bytes,
            messages: msgs,
        });
    }
    out
}

/// Live queues via ipcs.
pub fn live() -> Vec<MsgQueue> {
    let Ok(out) = std::process::Command::new("ipcs").arg("-q").output() else {
        return vec![];
    };
    if !out.status.success() {
        return vec![];
    }
    parse_ipcs(&String::from_utf8_lossy(&out.stdout))
}

/// /proc/sysvipc/msg — authoritative kernel view.
/// Columns: key msqid perms cbytes qnum lspid lrpid uid gid cuid cgid atime rcvtime ctime
#[derive(Debug, Clone, PartialEq)]
pub struct KernelQueue {
    pub key: u64,
    pub msqid: i32,
    pub perms: u32,
    pub cbytes: u64,
    pub qnum: u64,
    pub uid: u32,
    pub gid: u32,
}

pub fn parse_proc_sysvipc(text: &str) -> Vec<KernelQueue> {
    let mut out = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 9 || f[0] == "key" {
            continue;
        }
        let (Ok(key), Ok(msqid), Ok(cbytes), Ok(qnum)) = (
            u64::from_str_radix(f[0], 16),
            f[1].parse::<i32>(),
            f[3].parse::<u64>(),
            f[4].parse::<u64>(),
        ) else {
            continue;
        };
        let Ok(perms) = u32::from_str_radix(f[2], 8) else {
            continue;
        };
        let uid = f[7].parse().unwrap_or(0);
        let gid = f[8].parse().unwrap_or(0);
        out.push(KernelQueue {
            key,
            msqid,
            perms,
            cbytes,
            qnum,
            uid,
            gid,
        });
    }
    out
}

/// Live kernel queues.
pub fn live_kernel() -> Vec<KernelQueue> {
    std::fs::read_to_string("/proc/sysvipc/msg")
        .map(|t| parse_proc_sysvipc(&t))
        .unwrap_or_default()
}

/// Kernel msgmni/msgmnb/msgmax limits.
#[derive(Debug, Clone, Copy, Default)]
pub struct MsgLimits {
    pub msgmni: u64, // max queues
    pub msgmnb: u64, // max bytes per queue
    pub msgmax: u64, // max msg size
    pub msgmnb_pages: u64,
}

pub fn limits() -> MsgLimits {
    let read = |p: &str| {
        std::fs::read_to_string(p)
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0)
    };
    MsgLimits {
        msgmni: read("/proc/sys/kernel/msgmni"),
        msgmnb: read("/proc/sys/kernel/msgmnb"),
        msgmax: read("/proc/sys/kernel/msgmax"),
        msgmnb_pages: read("/proc/sys/kernel/msgmnb"),
    }
}

/// Queues exceeding 80% of msgmnb.
pub fn near_full(queues: &[KernelQueue], msgmnb: u64) -> Vec<&KernelQueue> {
    if msgmnb == 0 {
        return vec![];
    }
    queues
        .iter()
        .filter(|q| q.cbytes * 10 >= msgmnb * 8)
        .collect()
}

/// World-writable queues (perms & 0o002).
pub fn world_writable(queues: &[KernelQueue]) -> Vec<&KernelQueue> {
    queues.iter().filter(|q| q.perms & 0o002 != 0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_ipcs_fixture() {
        let t = "------ Message Queues --------\n\
                 key        msqid      owner      perms      used-bytes   messages    \n\
                 0x00000000 0          user       600        0            0           \n\
                 0x12345678 5          user       644        4096         3           \n";
        let v = parse_ipcs(t);
        assert_eq!(v.len(), 2);
        assert_eq!(v[1].msqid, 5);
        assert_eq!(v[1].used_bytes, 4096);
        assert_eq!(v[1].messages, 3);
    }

    #[test]
    fn parse_proc_fixture() {
        let t = "key        msqid      perms      cbytes     qnum       lspid lrpid   uid        gid        cuid       cgid       atime      rcvtime    ctime      \n\
                 00000000  0          600        0          0          0      0      1000      1000      1000      1000      0          0          0          \n";
        let v = parse_proc_sysvipc(t);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].uid, 1000);
    }

    #[test]
    fn world_writable_detect() {
        let q = KernelQueue {
            key: 0,
            msqid: 1,
            perms: 0o666,
            cbytes: 0,
            qnum: 0,
            uid: 0,
            gid: 0,
        };
        assert_eq!(world_writable(&[q]).len(), 1);
    }
}
