//! Load files from `assets/` on desktop and HTTP next to the page on web.

pub fn read_bytes(rel: &str) -> Result<Vec<u8>, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let path = format!("assets/{rel}");
        std::fs::read(&path).map_err(|e| format!("{path}: {e}"))
    }
    #[cfg(target_arch = "wasm32")]
    {
        let xhr = web_sys::XmlHttpRequest::new().map_err(|e| format!("{e:?}"))?;
        // Window documents forbid `responseType` on synchronous XHR.
        xhr.override_mime_type("text/plain; charset=x-user-defined")
            .map_err(|e| format!("{e:?}"))?;
        xhr.open_with_async("GET", rel, false)
            .map_err(|e| format!("{e:?}"))?;
        xhr.send().map_err(|e| format!("{e:?}"))?;
        let status = xhr.status().unwrap_or(0);
        if status != 200 {
            return Err(format!("GET {rel} -> {status}"));
        }
        let text = xhr
            .response_text()
            .map_err(|e| format!("{e:?}"))?
            .unwrap_or_default();
        let mut v = Vec::with_capacity(text.len());
        for c in text.chars() {
            let u = c as u32;
            v.push(if u < 256 { u as u8 } else { (u & 0xff) as u8 });
        }
        Ok(v)
    }
}

pub fn load_rgba(rel: &str) -> Result<(u32, u32, Vec<u8>), String> {
    // Procedural portraits have no file: an ink-dark stand-in holds the key
    // until the background bake (crate::portrait_art) replaces it.
    if rel.starts_with("portrait/") {
        return Ok((2, 2, [10, 8, 9, 255].repeat(4)));
    }
    let bytes = read_bytes(rel)?;
    decode_rgba(rel, &bytes)
}

/// Decode an image file's bytes the way load_rgba does.
pub fn decode_rgba(rel: &str, bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let img = image::load_from_memory(bytes).map_err(|e| format!("{rel}: {e}"))?;
    let max = if rel.ends_with(".png") { 256 } else { 1024 };
    let img = if img.width() > max || img.height() > max {
        img.resize(max, max, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    Ok((rgba.width(), rgba.height(), rgba.into_raw()))
}

pub fn shader_source(name: &str) -> String {
    let source = load_shader_source(name);
    if name == "hunt.wgsl" {
        // Plain module-scope constants work on both native and WebGL2.
        format!("{}{}", crate::warrior::material_tags_wgsl(), source)
    } else {
        source
    }
}

fn load_shader_source(name: &str) -> String {
    #[cfg(target_arch = "wasm32")]
    {
        match name {
            "hunt.wgsl" => include_str!("../assets/hunt.wgsl").into(),
            "flat.wgsl" => include_str!("../assets/flat.wgsl").into(),
            other => panic!("unknown shader {other}"),
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let path = format!("assets/{name}");
        std::fs::read_to_string(&path).unwrap_or_else(|_| match name {
            "hunt.wgsl" => include_str!("../assets/hunt.wgsl").into(),
            "flat.wgsl" => include_str!("../assets/flat.wgsl").into(),
            other => panic!("unknown shader {other}"),
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn hunt_shader_uses_shared_warrior_material_tags() {
        use crate::warrior::*;
        let source = super::shader_source("hunt.wgsl");
        for (name, value) in [
            ("MATTE_TAG", MATTE_TAG),
            ("HAIR_TAG", HAIR_TAG),
            ("EMISSIVE_TAG", EMISSIVE_TAG),
            ("EMISSIVE_THRESHOLD", EMISSIVE_THRESHOLD),
        ] {
            let decl = format!("const {name}: f32 = {value:?};");
            assert_eq!(source.matches(&decl).count(), 1, "{decl}");
        }
        assert!(source.contains("abs(vc.w - HAIR_TAG) < 0.01"));
        assert!(!super::shader_source("flat.wgsl").contains("HAIR_TAG"));

        let mesh = build(&CLARE);
        let alphas: std::collections::BTreeSet<u32> = mesh.verts.iter().map(|v| v.4 >> 24).collect();
        let expected: std::collections::BTreeSet<u32> = [MATTE_TAG, HAIR_TAG, EMISSIVE_TAG]
            .iter()
            .map(|tag| (tag * 255.0 + 0.5) as u32)
            .collect();
        assert_eq!(alphas, expected);
        let decoded = (HAIR_TAG * 255.0 + 0.5) as u32;
        assert!((decoded as f32 / 255.0 - HAIR_TAG).abs() < 0.01);

        let mut others = Vec::new();
        for id in ["yoma", "yoma_stretch", crate::yoma::SKITTER_MESH] {
            others.push((id, crate::yoma::build(&crate::yoma::look_for_mesh(id))));
        }
        others.push(("ophelia", crate::boss::build_ophelia()));
        others.push(("worm", crate::boss::build_worm()));
        for (id, mesh) in others {
            assert!(
                mesh.verts.iter().all(|v| ((v.4 >> 24) as f32 / 255.0 - HAIR_TAG).abs() >= 0.01),
                "{id} uses the hair material tag"
            );
        }
        assert_eq!(PLAIN >> 24, 0);
    }
}
