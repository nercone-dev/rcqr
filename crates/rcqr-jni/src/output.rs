use jni::objects::{JDoubleArray, JObject, JString, JValue};
use jni::sys::{jboolean, jint};
use jni::{Env, jni_sig, jni_str};
use rcqr::{Error, QRErrorCorrection, RCQR, Raster};

use crate::error::BridgeError;

/// What native methods give.
pub struct Output;

impl Output {
    /// What the symbol in an image says, as a `dev.nercone.rcqr.core.Reading`;
    /// `null` if there is none that can be read.
    pub fn reading<'local>(
        env: &mut Env<'local>,
        raster: &Raster,
    ) -> Result<JObject<'local>, BridgeError> {
        let reading = match RCQR::read(raster) {
            Ok(reading) => reading,
            Err(error) if error.is_of_device() => return Err(error.into()),
            Err(_) => return Ok(JObject::null()),
        };
        let code = reading.code();
        let text = match reading.text() {
            Ok(text) => JObject::from(JString::from_str(env, text)?),
            // It is in a character set that is not supported, or damaged.
            Err(_) => JObject::null(),
        };
        let data = env.byte_array_from_slice(&code.data())?;
        let level = code.error_correction();
        let level = QRErrorCorrection::ALL.iter().position(|&l| l == level);
        let places = reading.location().and_then(|location| location.corners());
        let [a, b, c, d] = places.ok_or(Error::Infinity)?;
        // Around the symbol, not row by row.
        let corners = [a.0, a.1, b.0, b.1, d.0, d.1, c.0, c.1];
        let places = JDoubleArray::new(env, corners.len())?;
        places.set_region(env, 0, &corners)?;
        let number = |value: usize| jint::try_from(value).map_err(|_| BridgeError::Argument);
        let arguments = [
            JValue::Object(&text),
            JValue::Object(&data),
            JValue::Bool(jboolean::from(reading.layered())),
            JValue::Int(number(level.unwrap_or(0))?),
            JValue::Int(number(code.version())?),
            JValue::Int(number(reading.restored())?),
            JValue::Object(&places),
        ];
        Ok(env.new_object(
            jni_str!("dev/nercone/rcqr/core/Reading"),
            jni_sig!("(Ljava/lang/String;[BZIII[D)V"),
            &arguments,
        )?)
    }
}
