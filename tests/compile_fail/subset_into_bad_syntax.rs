use errare::subsets;

// Using standalone #[subsets] (no derive(Error)) so rustc does not strip
// #[subset_into] as an inert helper attr before the macro sees it.
#[subsets(Big)]
pub enum Small {
    #[subset_into = "bad"]
    Foo(u32),
}

pub enum Big {
    Foo(u32),
}

fn main() {}
