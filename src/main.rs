use aws_lc_rs::digest::{SHA256, digest};

fn main() {
    let out = digest(&SHA256, b"cranelift + aws-lc + macOS arm64");
    println!("sha256 = {:x?}", out.as_ref());
}
