use std::any::Any;
use std::sync::OnceLock;

use jni::errors::ErrorPolicy;
use jni::exceptions::{JClassNotFoundException, JExceptionInInitializerError, JLinkageError, JOutOfMemoryError, JSecurityException};
use jni::objects::{JString, JThrowable, JValue};
use jni::refs::{Global, LoaderContext, Reference};
use jni::{Env, jni_sig, jni_str};

use crate::error::BridgeError;

/// Makes a `RuntimeException` of each failure and panic, also if there is no
/// memory for one: a method that only gave its default value then would say
/// something else, such as that a text does not fit.
pub struct Failure;

/// Thrown if no other exception can be made.
static OUT_OF_MEMORY: OnceLock<Global<JThrowable<'static>>> = OnceLock::new();

impl Failure {
    /// Makes what is needed once there is no memory left. Has to come before everything else.
    pub fn prepare(env: &mut Env) -> Result<(), BridgeError> {
        // The crate jni looks these classes up when something fails. If the memory ends in
        // the middle of that, it looks for them again, until the stack overflows.
        let context = LoaderContext::default();
        JOutOfMemoryError::lookup_class(env, &context)?;
        JSecurityException::lookup_class(env, &context)?;
        JClassNotFoundException::lookup_class(env, &context)?;
        JExceptionInInitializerError::lookup_class(env, &context)?;
        JLinkageError::lookup_class(env, &context)?;
        let message = JString::from_str(env, "There is too little memory")?;
        let exception = env.new_object(jni_str!("java/lang/RuntimeException"), jni_sig!("(Ljava/lang/String;)V"), &[JValue::Object(&message)])?;
        let exception = env.cast_local::<JThrowable>(exception)?;
        let exception = env.new_global_ref(exception)?;
        OUT_OF_MEMORY.get_or_init(|| exception);
        Ok(())
    }

    fn throw(env: &mut Env, message: String) {
        // An exception that is there already says more. Each call gives an error for what it throws, too.
        if !env.exception_check() {
            let _ = env.throw(message);
        }
        let is_useful = env.exception_occurred().is_some_and(|exception| {
            env.exception_clear();
            // The Kotlin side does not expect an `OutOfMemoryError`.
            let is_memory = JOutOfMemoryError::lookup_class(env, &LoaderContext::default()).and_then(|class| env.is_instance_of(&exception, &*class));
            !is_memory.unwrap_or(true) && env.throw(&exception).is_err() && env.exception_check()
        });
        if !is_useful && let Some(exception) = OUT_OF_MEMORY.get() {
            let _ = env.throw(exception);
        }
    }
}

impl<T: Default> ErrorPolicy<T, BridgeError> for Failure {
    type Captures<'unowned: 'native, 'native> = ();

    fn on_error<'unowned: 'native, 'native>(env: &mut Env<'unowned>, _: &mut (), error: BridgeError) -> jni::errors::Result<T> {
        Self::throw(env, error.to_string());
        Ok(T::default())
    }

    fn on_panic<'unowned: 'native, 'native>(env: &mut Env<'unowned>, _: &mut (), _: Box<dyn Any + Send + 'static>) -> jni::errors::Result<T> {
        Self::throw(env, "Internal failure".to_owned());
        Ok(T::default())
    }
}
