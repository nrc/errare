use errare::Error;

#[derive(Error)]
#[noctor]
enum NoctorEnum {
    Foo,
}

fn main() {
    let _ = NoctorEnum::foo();
}
