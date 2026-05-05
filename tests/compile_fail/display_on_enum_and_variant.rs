use errare::Error;

#[derive(Error)]
#[display("whole")]
enum Conflict {
    #[display("variant")]
    Foo,
}

fn main() {}
