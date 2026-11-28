//! The gate. Synthetic speech, scripted partials, no committed audio.

use horbm_duplex_poc::measure;

#[test]
fn the_loop_meets_the_duplex_gate() {
    let report = measure();
    println!("{}", report.text());
    assert!(
        report.pass,
        "rtf {:.4} response p50 {} ms barge {:?} nods {:?}",
        report.rtf,
        report.response_gap_p50_ms,
        report.barge_stop_ms,
        report.backchannel_after_voiced_ms
    );
    assert!(report.rtf < 1.0);
    assert!(report.response_gap_p50_ms < 300);
    assert!(report.barge_stop_ms.iter().all(|ms| *ms <= 160));
}
