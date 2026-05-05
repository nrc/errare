use errare::Error;

#[derive(Error)]
#[noctor]
struct NoctorStruct;

fn main() {
    let _ = NoctorStruct::new();
}
