use cerium::player::Player;

#[test]
fn mpv_reports_version() {
    let player = Player::new().expect("mpv handle must initialize");
    assert!(player.version().starts_with("mpv"));
}

#[test]
fn mpv_ignores_user_config() {
    let player = Player::new().expect("mpv handle must initialize");
    assert_eq!(player.get_option("config").as_deref(), Some("no"));
}
