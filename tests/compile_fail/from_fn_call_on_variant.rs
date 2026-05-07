use errare::Error;

fn some_fn(_s: String) -> Foo {
    Foo::Bar { msg: _s }
}

#[derive(Error)]
pub enum Foo {
    #[from(some_fn(@String))]
    Bar { msg: String },
}

fn main() {}
