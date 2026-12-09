mod encode;

fn main() -> windows::core::Result<()> {
    match encode::first_h264_hardware_encoder_name()? {
        Some(name) => println!("Encoder H.264 hardware: {name}"),
        None => println!("Tidak ada encoder H.264 hardware"),
    }

    Ok(())
}
