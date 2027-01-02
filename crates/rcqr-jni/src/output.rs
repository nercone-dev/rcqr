use jni::objects::{JDoubleArray, JObject, JString, JValue};
use jni::sys::{jboolean, jint, jlong};
use jni::{Env, jni_sig, jni_str};
use rcqr::{Error, QRErrorCorrection, RCQR, RCQR1Reading, RCQRSight, Raster};

use crate::error::BridgeError;

/// What native methods give.
pub struct Output;

impl Output {
    /// An array of dev.nercone.rcqr.core.Reading in image order.
    pub fn readings<'local>(env: &mut Env<'local>, raster: &Raster) -> Result<JObject<'local>, BridgeError> {
        Self::array(env, &RCQR::read_all(raster)?.iter().zip(0..).map(|(reading, id)| (id, reading)).collect::<Vec<_>>())
    }

    /// The same for what a tracker saw, in its order.
    pub fn sights<'local>(env: &mut Env<'local>, sights: &[RCQRSight<RCQR1Reading>]) -> Result<JObject<'local>, BridgeError> {
        Self::array(env, &sights.iter().map(|sight| (sight.id, &sight.reading)).collect::<Vec<_>>())
    }

    fn array<'local>(env: &mut Env<'local>, readings: &[(u64, &RCQR1Reading)]) -> Result<JObject<'local>, BridgeError> {
        let count = jint::try_from(readings.len()).map_err(|_| BridgeError::Argument)?;
        let array = env.new_object_array(count, jni_str!("dev/nercone/rcqr/core/Reading"), JObject::null())?;
        for (i, &(id, reading)) in readings.iter().enumerate() {
            let value = Self::reading(env, id, reading)?;
            array.set_element(env, i, &value)?;
        }
        Ok(array.into())
    }

    fn reading<'local>(env: &mut Env<'local>, id: u64, reading: &RCQR1Reading) -> Result<JObject<'local>, BridgeError> {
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
            JValue::Long(jlong::try_from(id).map_err(|_| BridgeError::Argument)?),
            JValue::Object(&text),
            JValue::Object(&data),
            JValue::Bool(jboolean::from(reading.layered())),
            JValue::Int(number(level.unwrap_or(0))?),
            JValue::Int(number(code.version())?),
            JValue::Int(number(reading.restored())?),
            JValue::Object(&places),
        ];
        Ok(env.new_object(jni_str!("dev/nercone/rcqr/core/Reading"), jni_sig!("(JLjava/lang/String;[BZIII[D)V"), &arguments)?)
    }
}
