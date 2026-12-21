use wasm_bindgen::prelude::*;

/// Authoritative revision and buffers for the browser editor.
#[wasm_bindgen]
pub struct Document {
    rui: String,
    rust: String,
    revision: u32,
}

#[wasm_bindgen]
impl Document {
    #[wasm_bindgen(constructor)]
    pub fn new(rui: String, rust: String, revision: u32) -> Self {
        Self { rui, rust, revision }
    }

    pub fn edit(&mut self, field: &str, value: &str, base: u32) -> Result<u32, JsValue> {
        if base != self.revision {
            return Err(JsValue::from_str("Конфликт ревизий"));
        }
        if value.encode_utf16().count() > 262_144 {
            return Err(JsValue::from_str("Слишком большой документ"));
        }
        let buffer = match field {
            "rui" => &mut self.rui,
            "rust" => &mut self.rust,
            _ => return Err(JsValue::from_str("Неизвестный буфер")),
        };
        if buffer != value {
            let next = self.revision.checked_add(1)
                .ok_or_else(|| JsValue::from_str("Переполнение ревизии"))?;
            *buffer = value.to_owned();
            self.revision = next;
        }
        Ok(self.revision)
    }

    pub fn diagnostic(&self) -> String {
        match rui_compiler::parse(&self.rui) {
            Ok(_) => String::new(),
            Err(error) => error.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_source() {
        let doc = Document::new("Window Demo \"Demo\" { Column { Label \"Hello\" } }".into(), String::new(), 0);
        assert!(doc.diagnostic().is_empty());
        let invalid = Document::new("broken".into(), String::new(), 0);
        assert!(!invalid.diagnostic().is_empty());
    }
}
