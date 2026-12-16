fn main(){
    // Keep winit's Windows event loop on the process main thread, while
    // allowing larger startup frames in the native resource dependencies.
    let target=std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let os=std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if os=="windows"&&target=="msvc"{
        println!("cargo:rustc-link-arg-bin=xray-rust=/STACK:33554432");
    }
}
