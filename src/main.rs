#![forbid(unsafe_code)]
fn main() {
    let qs = msg_queues::live_kernel();
    let lim = msg_queues::limits();
    println!(
        "queues={} msgmni={} msgmnb={} msgmax={}",
        qs.len(),
        lim.msgmni,
        lim.msgmnb,
        lim.msgmax
    );
    for q in &qs {
        println!(
            "id={:<4} key={:#010x} perms={:04o} bytes={} msgs={} uid={}",
            q.msqid, q.key, q.perms, q.cbytes, q.qnum, q.uid
        );
    }
    let ww = msg_queues::world_writable(&qs);
    if !ww.is_empty() {
        println!("WARNING: {} world-writable queues", ww.len());
    }
    let nf = msg_queues::near_full(&qs, lim.msgmnb);
    for q in nf {
        println!("near-full: id={} {}/{}", q.msqid, q.cbytes, lim.msgmnb);
    }
}
