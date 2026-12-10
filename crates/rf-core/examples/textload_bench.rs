//! How long a large text file takes to open: `cargo run --release -p rf-core --example textload_bench -- <file>`
fn main() {
    let p = std::env::args().nth(1).expect("dosya");
    let t = std::time::Instant::now();
    let f = rf_core::textload::TextFile::open(std::path::Path::new(&p)).unwrap();
    f.index_chunk();
    let first = f.line(0).unwrap();
    let ready = t.elapsed();
    f.index_all();
    println!("first line ready after {:?} ({} bytes), whole index {:?}, {} lines, {}", ready, first.len(), t.elapsed(), f.line_count(), f.encoding_name());
}
