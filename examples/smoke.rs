use errare::Error;

// A simple struct error with a display string and constructor.
#[derive(Debug, Error)]
#[display("not found: {id}")]
pub struct NotFound {
    pub id: u32,
}

// An enum error with per-variant display strings and constructors.
#[derive(Clone, Debug, Error)]
pub enum AppError {
    #[display("not found: {id}")]
    NotFound { id: u32 },

    #[display("permission denied for user {user}")]
    PermissionDenied { user: String },

    #[display("internal error")]
    #[noctor]
    Internal,
}

// Convert from NotFound into AppError automatically.
#[derive(Debug, Error)]
pub enum GatewayError {
    #[from]
    #[display("app error: {0}")]
    App(AppError),

    #[display("timeout after {ms}ms")]
    Timeout { ms: u64 },
}

fn look_up(id: u32) -> Result<String, NotFound> {
    if id == 42 {
        Ok("the answer".to_string())
    } else {
        Err(NotFound::new(id))
    }
}

fn handle(id: u32) -> Result<String, AppError> {
    look_up(id).map_err(|e| AppError::not_found(e.id))
}

fn gateway(id: u32) -> Result<String, GatewayError> {
    let result = handle(id)?;
    Ok(result)
}

fn main() {
    println!("{}", NotFound::new(7));

    println!("{}", AppError::not_found(7));
    println!("{}", AppError::permission_denied("alice"));
    println!("{}", AppError::Internal);

    match gateway(1) {
        Ok(v) => println!("ok: {v}"),
        Err(e) => println!("error: {e}"),
    }
    match gateway(42) {
        Ok(v) => println!("ok: {v}"),
        Err(e) => println!("error: {e}"),
    }
}
