use std::fmt;

/// Why a native method failed.
#[derive(Debug)]
pub enum BridgeError {
    /// The Java virtual machine refused something.
    JNI(jni::errors::Error),
    RCQR(rcqr::Error),
    /// An argument has a value that the method does not allow.
    Argument,
}

impl fmt::Display for BridgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BridgeError::JNI(error) => error.fmt(f),
            BridgeError::RCQR(error) => error.fmt(f),
            BridgeError::Argument => f.write_str("Invalid argument"),
        }
    }
}

impl std::error::Error for BridgeError {}

impl From<jni::errors::Error> for BridgeError {
    fn from(error: jni::errors::Error) -> BridgeError {
        BridgeError::JNI(error)
    }
}

impl From<rcqr::Error> for BridgeError {
    fn from(error: rcqr::Error) -> BridgeError {
        BridgeError::RCQR(error)
    }
}
