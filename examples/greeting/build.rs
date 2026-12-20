fn main() -> Result<(), Box<dyn std::error::Error>> {
    rui_build::compile("greeting")?;
    rui_build::compile("second")
}
