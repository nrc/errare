use errare::Error;

#[derive(Error)]
#[from(.code = @.msg)]
pub struct Foo {
    pub msg: String,
    pub code: u32,
}

fn main() {}
