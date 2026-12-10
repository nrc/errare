use errare::Error;

#[derive(Debug, Error)]
#[subsets(Target, Wrapper into Wrapped(@))]
pub enum Source {
    #[trace(on-drop)]
    A(String),
}

#[derive(Debug, Error)]
pub enum Target {
    A(String),
}

#[derive(Debug, Error)]
pub enum Wrapper {
    Wrapped(Source),
}

fn main() {}
