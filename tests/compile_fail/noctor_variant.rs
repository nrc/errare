use errare::Error;

#[derive(Error)]
enum NoctorVariant {
    #[noctor]
    Skipped,
    Generated,
}

fn main() {
    let _ = NoctorVariant::skipped();
}
