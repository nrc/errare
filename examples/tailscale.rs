pub mod foreign {
    #[derive(Debug, Clone)]
    pub struct SerdeError;

    #[derive(Debug, Clone)]
    pub struct HttpError;

    #[derive(Debug, Clone, errare::Display)]
    #[display("https://www.ncameron.org/")]
    pub struct Url;

    #[derive(Debug, Clone)]
    pub struct UrlParseError;
}

mod connect {
    #[derive(errare::Error, Debug, Clone)]
    #[from(Self::io_error(@std::io::Error))]
    pub enum ConnectionError {
        #[display("internal error during connection: {0}")]
        #[from(@crate::foreign::UrlParseError, 0 = InternalErrorKind::Url)]
        #[from(@crate::foreign::SerdeError, 0 = InternalErrorKind::SerDe)]
        #[from(@crate::foreign::HttpError, 0 = InternalErrorKind::Http)]
        Internal(InternalErrorKind),

        #[display("Network error")]
        NetworkError,
    }

    #[derive(Debug, Clone, Copy, Eq, PartialEq, errare::Display)]
    #[errare::subsets(crate::InternalErrorKind)]
    pub enum InternalErrorKind {
        #[display("URL parsing error")]
        Url,
        #[display("unsuccessful HTTP request or upgrade")]
        Http,
        #[display("serialization/deserialization error")]
        SerDe,
        #[display("message format error")]
        MessageFormat,
        #[display("I/O error")]
        Io,
        #[display("challenge too long")]
        Challenge,
    }

    impl ConnectionError {
        pub fn io_error(err: std::io::Error) -> Self {
            // tracing::error!("could not read {field} from {stage} message: {err}");

            if crate::is_network_error(&err) {
                ConnectionError::NetworkError
            } else {
                ConnectionError::Internal(InternalErrorKind::Io)
            }
        }
    }
}

mod map_stream {
    #[derive(errare::Error, Debug, Clone)]
    #[subsets(crate::InternalErrorKind)]
    pub enum MapStreamError {
        #[display("serialization error")]
        #[from(@crate::foreign::SerdeError)]
        SerDe,
        #[display("unsuccessful HTTP request or upgrade")]
        #[from(@crate::foreign::HttpError)]
        Http,
    }
}

mod ping {
    #[derive(errare::Error, Debug, Clone)]
    pub enum PingError {
        #[display("HTTP error")]
        #[from(@crate::foreign::HttpError)]
        HttpError,
        #[display("internal error during ping: {0}")]
        #[from(@crate::foreign::UrlParseError, 0 = InternalErrorKind::Url)]
        InternalError(InternalErrorKind),
    }

    #[derive(Debug, Copy, Clone, Eq, PartialEq, errare::Display)]
    #[errare::subsets(crate::InternalErrorKind)]
    pub enum InternalErrorKind {
        #[display("URL parsing error")]
        Url,
        #[display("Ping request with invalid format (missing payload)")]
        MessageFormat,
    }
}

mod register {
    use crate::foreign::Url;

    #[derive(errare::Error, Debug, Clone)]
    pub enum RegistrationError {
        #[display("machine was not authorized by control to join tailnet")]
        MachineNotAuthorized(Option<Url>),
        #[display("error during registration: {0}")]
        // TODO would be nice to move these to InternalErrorKind some how
        #[from(@crate::foreign::UrlParseError, 0 = InternalErrorKind::Url)]
        #[from(@crate::foreign::SerdeError, 0 = InternalErrorKind::SerDe)]
        #[from(@crate::foreign::HttpError, 0 = InternalErrorKind::Http)]
        #[from(@core::str::Utf8Error, 0 = InternalErrorKind::Http)]
        Internal(InternalErrorKind),
    }

    #[derive(Debug, Copy, Clone, errare::Display)]
    #[errare::subsets(crate::InternalErrorKind)]
    pub enum InternalErrorKind {
        #[display("URL parsing error")]
        Url,
        #[display("erialization/deserialization error")]
        SerDe,
        #[display("invalid UTF8")]
        Utf8,
        #[display("HTTP error")]
        Http,
    }
}

/// An error which occured while connecting to the control server or control plane.
#[derive(errare::Error, Debug, Clone)]
pub enum Error {
    /// A machine was not authorized by control to join tailnet; authorize via the supplied URL.
    #[display("machine was not authorized by control to join tailnet")]
    MachineNotAuthorized(foreign::Url),

    /// The user supplied an invalid URL.
    #[display("invalid URL: {0}")]
    InvalidUrl(foreign::Url),

    /// Some kind of networking error, e.g., HTTP, TLS.
    ///
    /// These might be addressed by retrying, or might be an unresolvable error.
    ///
    /// [`Operation`] is intended to be informational, rather then inspected during handling.
    #[display("A networking error occurred in {0}")]
    #[from(@foreign::HttpError, 0 = Operation::ConnectToControlServer)]
    NetworkError(Operation),

    /// An internal error that users of the library are not expected to handle.
    ///
    /// [`InternalErrorKind`] and [`Operation`] are intended to be informational, rather then
    /// inspected during handling.
    #[display("{0} error in {1}")]
    Internal(InternalErrorKind, Operation),
}

// TODO need to be able to mapping in subsets or something like that
// impl From<ConnectionError> for crate::Error {
//     fn from(e: ConnectionError) -> Self {
//         match e {
//             ConnectionError::Internal(k) => {
//                 crate::Error::Internal(k.into(), crate::Operation::ConnectToControlServer)
//             }
//             ConnectionError::NetworkError => {
//                 crate::Error::NetworkError(crate::Operation::ConnectToControlServer)
//             }
//         }
//     }
// }

// impl From<MapStreamError> for crate::Error {
//     fn from(e: MapStreamError) -> Self {
//         match e {
//             MapStreamError::SerDe => crate::Error::Internal(
//                 crate::InternalErrorKind::SerDe,
//                 crate::Operation::MapRequest,
//             ),
//             MapStreamError::Http => {
//                 crate::Error::Internal(crate::InternalErrorKind::Http, crate::Operation::MapRequest)
//             }
//         }
//     }
// }

// impl From<RegistrationError> for crate::Error {
//     fn from(e: RegistrationError) -> Self {
//         match e {
//             RegistrationError::MachineNotAuthorized(Some(u)) => {
//                 crate::Error::MachineNotAuthorized(u)
//             }
//             RegistrationError::MachineNotAuthorized(None) => crate::Error::Internal(
//                 crate::InternalErrorKind::MachineAuthorization,
//                 crate::Operation::Registration,
//             ),
//             RegistrationError::Internal(k) => {
//                 crate::Error::Internal(k.into(), crate::Operation::Registration)
//             }
//             RegistrationError::NetworkError => {
//                 crate::Error::NetworkError(crate::Operation::Registration)
//             }
//         }
//     }
// }

impl Error {
    pub fn io_error(err: std::io::Error, op: Operation) -> Self {
        if crate::is_network_error(&err) {
            Error::NetworkError(op)
        } else {
            Error::Internal(InternalErrorKind::Io, op)
        }
    }
}

/// What kind of internal error has occured.
///
/// This is intended to be useful for reporting a crash to an end user, rather than being handled.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Eq, PartialEq, errare::Display)]
pub enum InternalErrorKind {
    /// An error in URL parsing.
    #[display("URL parsing error")]
    Url,
    /// An unsuccessful HTTP request or upgrade.
    #[display("unsuccessful HTTP request or upgrade")]
    Http,
    /// An error in serialization or deserialization.
    #[display("erialization/deserialization error")]
    SerDe,
    /// An error in I/O.
    #[display("I/O error")]
    Io,
    /// An invalid message format.
    #[display("message format error")]
    MessageFormat,
    /// An error parsing a string as UTF8.
    #[display("invalid UTF8")]
    Utf8,
    /// Tailscale challenge packet.
    #[display("error with Tailscale challenge packet")]
    Challenge,
    /// The user's machine was not authorized to register with a Tailnet and there is no URL for
    /// the user to authorize at.
    #[display("Machine not authorized to register with Tailnet")]
    MachineAuthorization,
}

/// The phase of connecting the control plane to a Tailnet in which an error occurs.
#[derive(Debug, Clone, Copy, Eq, PartialEq, errare::Display)]
pub enum Operation {
    /// Requesting a net map.
    #[display("net map request")]
    MapRequest,
    /// Connecting to a control server.
    #[display("connection to control server")]
    ConnectToControlServer,
    /// Registering the user's device with a Tailnet.
    #[display("registration")]
    Registration,
}

/// Returns true if the input io error should be classed as a network error.
fn is_network_error(err: &std::io::Error) -> bool {
    use std::io::ErrorKind::*;
    matches!(
        err.kind(),
        ConnectionRefused
            | ConnectionReset
            | HostUnreachable
            | NetworkUnreachable
            | ConnectionAborted
            | NotConnected
            | TimedOut
            | AddrInUse
            | AddrNotAvailable
            | Interrupted
            | NetworkDown
    )
}

pub fn main() -> Result<(), Error> {
    Ok(())
}
