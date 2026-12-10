//! Trying the WASAPI output by hand: `cargo run --release -p rf-player --example wasapi_check -- <audio file>`
//! (run it with a quiet file).

fn main() -> anyhow::Result<()> {
    let path = std::env::args().nth(1).expect("dosya");
    let sink = rf_player::wasapi_sink()?;
    println!("device: {} Hz, {} channels", sink.sample_rate(), sink.channels());
    let mut p = rf_player::Player::new(rf_player::open(std::path::Path::new(&path))?, sink);
    p.play();
    for _ in 0..6 {
        std::thread::sleep(std::time::Duration::from_millis(250));
        println!("{:?}", p.state());
    }
    Ok(())
}
