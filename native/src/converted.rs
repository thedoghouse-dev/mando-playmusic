//! Translate compatible Butterchurn data into MilkDrop text. Never execute JavaScript.
use serde_json::Value;
use std::fmt::Write;
fn key(k: &str) -> &str {
    match k {
        "rating" => "fRating",
        "gammaadj" => "fGammaAdj",
        "decay" => "fDecay",
        "echo_zoom" => "fVideoEchoZoom",
        "echo_alpha" => "fVideoEchoAlpha",
        "echo_orient" => "nVideoEchoOrientation",
        "wave_mode" => "nWaveMode",
        "wave_a" => "fWaveAlpha",
        "wave_scale" => "fWaveScale",
        "wave_smoothing" => "fWaveSmoothing",
        "wave_mystery" => "fWaveParam",
        "wave_brighten" => "bMaximizeWaveColor",
        "wave_dots" => "bWaveDots",
        "wave_thick" => "bWaveThick",
        "additivewave" => "bAdditiveWaves",
        "wave_additive" => "bAdditiveWaves",
        "wrap" => "bTexWrap",
        "brighten" => "bBrighten",
        "darken" => "bDarken",
        "invert" => "bInvert",
        "solarize" => "bSolarize",
        "mv_x" => "nMotionVectorsX",
        "mv_y" => "nMotionVectorsY",
        "darken_center" => "bDarkenCenter",
        "red_blue" => "bRedBlueStereo",
        "bmotionvectorson" => "bMotionVectorsOn",
        "warpanimspeed" => "fWarpAnimSpeed",
        "warpscale" => "fWarpScale",
        "fshader" => "fShader",
        "zoomexp" => "fZoomExponent",
        "wave_mod_alpha" | "modwavealphabyvolume" => "bModWaveAlphaByVolume",
        "modwavealphastart" => "fModWaveAlphaStart",
        "modwavealphaend" => "fModWaveAlphaEnd",
        _ => k,
    }
}
fn values(out: &mut String, v: &Value, prefix: &str) {
    if let Some(map) = v["baseVals"].as_object() {
        for (name, n) in map {
            if n.is_number() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                let k = if prefix.is_empty() {
                    key(name)
                } else if prefix.starts_with("wavecode_") {
                    match name.as_str() {
                        "spectrum" => "bSpectrum",
                        "usedots" => "bUseDots",
                        "thick" => "bDrawThick",
                        "additive" => "bAdditive",
                        _ => name,
                    }
                } else if name == "thickoutline" {
                    "thickOutline"
                } else {
                    name
                };
                let _ = writeln!(out, "{prefix}{k}={n}");
            }
        }
    }
}
// Translate Butterchurn's arithmetic helpers without running preset JS.
// Process nested calls inside out and cap generated code for untrusted packs.
fn arithmetic(text: &str) -> Option<String> {
    let mut stack = Vec::new();
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '(' => {
                let start = out.trim_end().len();
                let name = out[..start]
                    .rsplit(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .next()?;
                let op = match name {
                    "div" | "mod" => Some((start - 3, name == "mod")),
                    _ => None,
                };
                stack.push((out.len() + 1, None, op));
            }
            ',' => {
                if let Some((_, split, _)) = stack.last_mut() {
                    *split = Some(out.len())
                }
            }
            ')' => {
                let (begin, comma, op) = stack.pop()?;
                if let Some((at, modulo)) = op {
                    let split = comma?;
                    let a = &out[begin..split];
                    let b = &out[split + 1..];
                    if a.trim().is_empty() || b.trim().is_empty() {
                        return None;
                    }
                    let replacement = if modulo {
                        // EEL % is integer-only. JS remainder truncates the quotient toward zero.
                        format!("if(({b}),sign(({a}))*(abs(({a}))-floor(abs(({a})/({b})))*abs(({b}))),0)")
                    } else {
                        format!("if(({b}),(({a})/({b})),0)")
                    };
                    out.truncate(at);
                    out.push_str(&replacement);
                    if out.len() > 16384 {
                        return None;
                    }
                    continue;
                }
            }
            _ => (),
        }
        out.push(c);
    }
    stack.is_empty().then_some(out)
}
fn equations(out: &mut String, value: &Value, key: &str, prefix: &str) {
    let Some(text) = value[key].as_str() else {
        return;
    };
    let text = text
        .replace("Math.", "")
        .replace("a.", "")
        .replace("ifcond(", "if(");

    for (i, line) in text
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.contains(['\r', '\n', '{', '}', '[', ']']))
        .filter_map(arithmetic)
        .enumerate()
    {
        let _ = writeln!(out, "{prefix}{}={line};", i + 1);
    }
}
// The MilkDrop include file packs blur scale/bias pairs into _c5 and _c6.
// Map whole tokens so names like textureScale or mixColor survive translation.
fn shader(source: &str) -> String {
    let mut result = String::with_capacity(source.len());
    let mut chars = source.char_indices().peekable();
    while let Some((start, c)) = chars.next() {
        if !c.is_ascii_alphabetic() && c != '_' {
            result.push(c);
            continue;
        }
        while chars
            .peek()
            .is_some_and(|(_, ch)| ch.is_ascii_alphanumeric() || *ch == '_')
        {
            chars.next();
        }
        let end = chars.peek().map_or(source.len(), |(i, _)| *i);
        let id = &source[start..end];
        result.push_str(match id {
            "vec2" => "float2",
            "vec3" => "float3",
            "vec4" => "float4",
            "mat2" => "float2x2",
            "mat3" => "float3x3",
            "mat4" => "float4x4",
            "texture"
                if source[end..]
                    .trim_start()
                    .strip_prefix('(')
                    .is_some_and(|args| args.trim_start().starts_with("sampler_noisevol_")) =>
            {
                "tex3D"
            }
            "texture" | "texture2D" => "tex2D",
            "texture3D" => "tex3D",
            "mix" => "lerp",
            "fract" => "frac",
            "inversesqrt" => "rsqrt",
            "mod" => "fmod",
            "uint" => "int",
            "scale1" => "_c5.x",
            "bias1" => "_c5.y",
            "scale2" => "_c5.z",
            "bias2" => "_c5.w",
            "scale3" => "_c6.x",
            "bias3" => "_c6.y",
            "highp" | "mediump" | "lowp" => "",
            _ => id,
        });
    }
    lower_matrices(&result)
}

// Butterchurn writes GLSL matrices one column at a time. Lactea's HLSL
// frontend cannot assign indexed matrix elements. Build the columns as
// vectors and use a transposed constructor, reversing mul's operands.
fn lower_matrices(code: &str) -> String {
    let mut scalars = std::collections::HashSet::new();
    let mut matrices = std::collections::HashMap::new();
    let mut text = String::new();
    for line in code.lines() {
        let mut words = line.split_whitespace();
        if let (Some(kind), Some(name), None) = (
            words.next(),
            words.next().and_then(|s| s.strip_suffix(';')),
            words.next(),
        ) {
            if kind == "float" {
                scalars.insert(name);
            }
            let n = match kind {
                "float2x2" => 2,
                "float3x3" => 3,
                _ => 0,
            };
            if n > 0 && name.len() < 128 && matrices.len() < 64 {
                matrices.insert(name, n);
                for col in 0..n {
                    let _ = writeln!(text, "float{n} {name}_col{col};");
                }
                continue;
            }
        }
        // A scaled matrix assigned to a second matrix is a per-column operation.
        if let Some((dest, rhs)) = line.trim().split_once(" = ") {
            if let Some(&n) = matrices.get(dest) {
                if let Some((src, factor)) = rhs
                    .strip_prefix('(')
                    .and_then(|s| s.strip_suffix(");"))
                    .and_then(|s| s.split_once(" * "))
                {
                    if matrices.get(src) == Some(&n) && factor.parse::<f32>().is_ok() {
                        for col in 0..n {
                            let _ = writeln!(text, "{dest}_col{col} = {src}_col{col} * {factor};");
                        }
                        continue;
                    }
                }
            }
        }
        let _ = writeln!(text, "{line}");
    }
    for (name, n) in &matrices {
        for i in 0..*n {
            for suffix in [format!("[int({i})]"), format!("[{i}u]"), format!("[{i}]")] {
                text = text.replace(&format!("{name}{suffix}"), &format!("{name}_col{i}"));
            }
        }
    }
    // Rewrite parenthesized products from the inside out. Preserve scalar
    // operations and ordinary function calls.
    let mut output = String::new();
    let mut starts = vec![];
    for c in text.chars() {
        if c == '(' {
            starts.push(output.len());
        }
        if c == ')' {
            if let Some(start) = starts.pop() {
                let expr = &output[start + 1..];
                if expr.len() < 8192 {
                    let mut depth = 0;
                    let mut op = None;
                    for (i, ch) in expr.char_indices() {
                        match ch {
                            '(' => depth += 1,
                            ')' => depth -= 1,
                            '*' | ',' if depth == 0 => op = Some((i, ch)),
                            _ => (),
                        }
                    }
                    let rewrite = if let Some((i, kind)) = op {
                        let (left, right) = (expr[..i].trim(), expr[i + 1..].trim());
                        if kind == ',' && output[..start].trim_end().ends_with("greaterThan") {
                            Some((
                                output[..start].trim_end().len() - "greaterThan".len(),
                                format!("(1.0 - step({left},{right}))"),
                            ))
                        } else if kind == ','
                            && output[..start].trim_end().ends_with("greaterThanEqual")
                        {
                            Some((
                                output[..start].trim_end().len() - "greaterThanEqual".len(),
                                format!("step({right},{left})"),
                            ))
                        } else if kind == '*' {
                            let ctor = |s: &str| {
                                matrices.get(s).map(|n| {
                                    let cols = (0..*n)
                                        .map(|j| format!("{s}_col{j}"))
                                        .collect::<Vec<_>>()
                                        .join(",");
                                    format!("float{n}x{n}({cols})")
                                })
                            };
                            if let Some(m) = right
                                .strip_prefix("-(")
                                .and_then(|s| s.strip_suffix(')'))
                                .and_then(ctor)
                            {
                                Some((start, format!("(-mul({m},{left}))")))
                            } else if let Some(m) = ctor(right) {
                                Some((start, format!("mul({m},{left})")))
                            } else if let Some((cols, scale)) = right
                                .strip_prefix("mul(float2x2(")
                                .and_then(|v| v.strip_suffix(')'))
                                .and_then(|v| v.split_once("),"))
                                .filter(|(_, v)| v.starts_with("(q") && v.contains(" * "))
                            {
                                // v * (scalar * M) is a vector-matrix product, not elementwise multiplication.
                                Some((start, format!("mul(float2x2({cols}),({left} * {scale}))")))
                            } else if right.starts_with("float2x2(") {
                                Some((start, format!("mul({right},{left})")))
                            } else if let Some(&n) =
                                matrices.get(left).filter(|_| scalars.contains(right))
                            {
                                let cols = (0..n)
                                    .map(|j| format!("{left}_col{j}*{right}"))
                                    .collect::<Vec<_>>()
                                    .join(",");
                                Some((start, format!("float{n}x{n}({cols})")))
                            } else if let Some(m) = ctor(left) {
                                Some((start, format!("mul({right},{m})")))
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    } else if let Some((left, right)) = expr.split_once(" - ").filter(|(l, r)| {
                        matrices.contains_key(l) && r.starts_with('(') && r.ends_with(')')
                    }) {
                        let n = matrices[left];
                        let cols = (0..n)
                            .map(|j| format!("{left}_col{j}-{right}"))
                            .collect::<Vec<_>>()
                            .join(",");
                        Some((start, format!("float{n}x{n}({cols})")))
                    } else {
                        None
                    };
                    if let Some((at, replacement)) = rewrite {
                        output.truncate(at);
                        output.push_str(&replacement);
                        continue;
                    }
                }
            }
        }
        output.push(c);
    }
    output
}
fn convert(v: &Value) -> Option<Vec<u8>> {
    v["baseVals"].as_object()?;
    let mut out = String::new();
    if ["warp", "comp"]
        .iter()
        .any(|k| v[k].as_str().is_some_and(|s| s.contains("shader_body")))
    {
        out.push_str(
            "MILKDROP_PRESET_VERSION=201\nPSVERSION=2\nPSVERSION_WARP=2\nPSVERSION_COMP=2\n",
        );
    }
    out.push_str("[preset00]\n");
    values(&mut out, v, "");
    // Butterchurn defaults differ from MD2 for omitted color and motion fields.
    for (name, val) in [
        ("wave_r", "1"),
        ("wave_g", "1"),
        ("wave_b", "1"),
        ("wave_x", "0.5"),
        ("wave_y", "0.5"),
        ("mv_a", "1"),
    ] {
        if v["baseVals"].get(name).is_none() {
            let _ = writeln!(out, "{name}={val}");
        }
    }
    for (k, p) in [
        ("init_eqs_str", "per_frame_init_"),
        ("frame_eqs_str", "per_frame_"),
        ("pixel_eqs_str", "per_pixel_"),
    ] {
        equations(&mut out, v, k, p);
    }
    for (kind, base, code) in [
        ("shapes", "shapecode", "shape"),
        ("waves", "wavecode", "wave"),
    ] {
        if let Some(items) = v[kind].as_array() {
            for (i, item) in items.iter().take(4).enumerate() {
                values(&mut out, item, &format!("{base}_{i}_"));
                for (k, p) in [
                    ("init_eqs_str", "init"),
                    ("frame_eqs_str", "per_frame"),
                    ("point_eqs_str", "per_point"),
                ] {
                    equations(&mut out, item, k, &format!("{code}_{i}_{p}"));
                }
            }
        }
    }
    // Common converted GLSL shader bodies use HLSL-equivalent vector and sampler operations.
    for pass in ["warp", "comp"] {
        if let Some(body) = v[pass].as_str().filter(|s| s.contains("shader_body")) {
            // Keep declarations preceding shader_body, including mutable locals and texture samplers.
            let translated = shader(body);
            for (i, line) in translated.lines().enumerate() {
                let _ = writeln!(out, "{pass}_{}=`{line}", i + 1);
            }
        }
    }
    Some(out.into_bytes())
}
// Normalize common legacy encodings before looking for [preset00].
pub fn decode_file(bytes: &[u8]) -> Vec<u8> {
    if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        let units = bytes[2..].chunks_exact(2).map(|p| {
            if bytes[0] == 0xff {
                u16::from_le_bytes([p[0], p[1]])
            } else {
                u16::from_be_bytes([p[0], p[1]])
            }
        });
        return String::from_utf16_lossy(&units.collect::<Vec<_>>()).into_bytes();
    }
    bytes
        .strip_prefix(b"\xef\xbb\xbf")
        .unwrap_or(bytes)
        .to_vec()
}

// The MilkDrop reader stops on the first gap in numbered code. Preserve
// numeric order while accepting zero-based and sparse exporter output.
pub fn infer_versions(data: Vec<u8>) -> Vec<u8> {
    let text = std::str::from_utf8(&data)
        .map(str::to_owned)
        .unwrap_or_else(|_| data.iter().map(|&b| b as char).collect());
    let mut lines = String::new();
    let mut groups =
        std::collections::BTreeMap::<String, std::collections::BTreeMap<u32, &str>>::new();
    let mut versions = [None; 4];
    for line in text.split(['\r', '\n']).filter(|l| !l.trim().is_empty()) {
        if let Some((key, value)) = line.trim_start().split_once('=') {
            let k = key.trim().to_ascii_lowercase();
            if let Some(i) = [
                "milkdrop_preset_version",
                "psversion",
                "psversion_warp",
                "psversion_comp",
            ]
            .iter()
            .position(|&name| name == k)
            {
                if let Ok(n) = value.trim().parse::<u32>() {
                    versions[i] = Some(n);
                    continue;
                }
            }
            let prefix = k.trim_end_matches(|c: char| c.is_ascii_digit());
            if matches!(
                prefix,
                "warp_" | "comp_" | "per_frame_init_" | "per_frame_" | "per_pixel_"
            ) {
                if let Ok(index) = k[prefix.len()..].parse::<u32>() {
                    groups
                        .entry(prefix.into())
                        .or_default()
                        .insert(index, value.trim_start());
                    continue;
                }
            }
        }
        let _ = writeln!(lines, "{line}");
    }
    let [file, global, warp, comp] = versions;
    let mut out = String::new();
    if groups.contains_key("warp_") || groups.contains_key("comp_") {
        let pass = |key: &str, v: Option<u32>| {
            v.or(global)
                .unwrap_or(if groups.contains_key(key) { 2 } else { 0 })
        };
        let w = pass("warp_", warp);
        let c = pass("comp_", comp);
        let _ = writeln!(
            out,
            "MILKDROP_PRESET_VERSION={}\nPSVERSION={}\nPSVERSION_WARP={w}\nPSVERSION_COMP={c}",
            file.unwrap_or(201).max(201),
            w.max(c)
        );
    } else {
        for (key, v) in [
            "MILKDROP_PRESET_VERSION",
            "PSVERSION",
            "PSVERSION_WARP",
            "PSVERSION_COMP",
        ]
        .into_iter()
        .zip(versions)
        {
            if let Some(v) = v {
                let _ = writeln!(out, "{key}={v}");
            }
        }
    }
    out.push_str(&lines);
    for (prefix, items) in groups {
        for (i, value) in items.into_values().enumerate() {
            let _ = writeln!(out, "{prefix}{}={value}", i + 1);
        }
    }
    out.into_bytes()
}
pub fn presets(name: &str, bytes: &[u8]) -> Vec<(String, Vec<u8>, Option<String>)> {
    if !name.to_lowercase().ends_with(".json") {
        return vec![(
            name.trim_end_matches(".milk").into(),
            bytes.to_owned(),
            None,
        )];
    }
    let Ok(v) = serde_json::from_slice::<Value>(bytes) else {
        return vec![];
    };
    if let Some(data) = convert(&v) {
        return vec![(
            v["name"]
                .as_str()
                .unwrap_or(name.trim_end_matches(".json"))
                .into(),
            data,
            Some(v.to_string()),
        )];
    }
    if let Some(entries) = v["presets"].as_array() {
        return entries
            .iter()
            .filter_map(|e| {
                let source = &e["source"];
                let data = if e["format"] == "milk" {
                    source.as_str()?.as_bytes().to_vec()
                } else if let Some(s) = source.as_str() {
                    convert(&serde_json::from_str(s).ok()?)?
                } else {
                    convert(source)?
                };
                let json = if e["format"] == "milk" {
                    None
                } else {
                    Some(
                        source
                            .as_str()
                            .map(str::to_owned)
                            .unwrap_or_else(|| source.to_string()),
                    )
                };
                Some((e["name"].as_str().unwrap_or("Untitled").into(), data, json))
            })
            .collect();
    }
    v.as_object()
        .into_iter()
        .flatten()
        .filter_map(|(name, v)| Some((name.clone(), convert(v)?, Some(v.to_string()))))
        .collect()
}
