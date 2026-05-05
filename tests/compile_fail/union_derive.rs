use errare::Error;

#[derive(Error)]
union MyUnion {
    x: u32,
    y: f32,
}

fn main() {}
