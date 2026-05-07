use errare::Error;

#[derive(Debug, Error)]
#[subsets(Target into Wrapped(.0))]
pub enum Source {
    A(String),
}

pub enum Target {
    Wrapped(String),
}

fn main() {}
