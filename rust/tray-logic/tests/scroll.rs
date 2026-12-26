use swaydesk_tray_logic::scroll::Steps;

#[test]
fn a_wheel_notch_is_120() {
    let mut s = Steps::default();
    assert_eq!((s.wheel(1.0), s.wheel(-1.0)), (Some(120), Some(-120)));
}

#[test]
fn a_fraction_of_a_notch_adds_up_and_zero_is_never_sent() {
    let mut s = Steps::default();
    assert_eq!(s.wheel(0.001), None);
    assert_eq!(s.wheel(0.0), None);
}

#[test]
fn small_wheel_deltas_are_added_up_not_dropped() {
    let mut s = Steps::default();
    // 0,05 de um degrau = 6: manda quando junta o mínimo (15)
    assert_eq!((s.wheel(0.05), s.wheel(0.05), s.wheel(0.05)), (None, None, Some(18)));
    assert_eq!(s.wheel(0.05), None);
}

#[test]
fn touchpad_pixels_become_whole_notches() {
    let mut s = Steps::default();
    let sent: Vec<i32> = (0..10).filter_map(|_| s.pixels(7.0)).collect();
    assert_eq!(sent, [120, 120]); // 70 px: dois degraus, sobram 10
    assert_eq!(s.pixels(-70.0), Some(-240));
}
