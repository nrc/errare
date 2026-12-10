pub struct NoDebug;

#[derive(errare::From)]
#[from]
pub struct Wrapper(NoDebug);

fn main() {}
