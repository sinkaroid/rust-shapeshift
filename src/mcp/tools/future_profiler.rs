use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VariantMetrics {
    pub name: String,
    pub raw_payload: String,
    pub estimated_size_bytes: usize,
    pub requires_boxing: bool,
    pub recommended_boxed_type: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct FutureSizeProfile {
    pub type_name: String,
    pub is_enum: bool,
    pub unboxed_total_size_bytes: usize,
    pub squashed_size_bytes: usize,
    pub memory_reduction_percent: String,
    pub heavy_variants: Vec<VariantMetrics>,
    pub squashed_code_recommendation: String,
    pub static_assertion_snippet: String,
    pub architectural_advisory: String,
}

const STACK_SQUASH_THRESHOLD_BYTES: usize = 128;

pub fn profile_future_size(type_code: &str) -> FutureSizeProfile {
    let (name, is_enum, variants) = parse_variants_or_fields(type_code);

    let max_variant_size = variants
        .iter()
        .map(|v| v.estimated_size_bytes)
        .max()
        .unwrap_or(0);
    // Discriminant is typically 1 to 8 bytes, plus alignment
    let unboxed_total = if is_enum {
        if max_variant_size == 0 {
            1
        } else {
            // align to 8
            let with_disc = max_variant_size + 8;
            (with_disc + 7) & !7
        }
    } else {
        variants.iter().map(|v| v.estimated_size_bytes).sum()
    };

    let mut heavy_variants = Vec::new();
    let mut squashed_variants_code = Vec::new();

    for v in &variants {
        if v.estimated_size_bytes > STACK_SQUASH_THRESHOLD_BYTES {
            heavy_variants.push(v.clone());
            squashed_variants_code.push(format!("    {}({}),", v.name, v.recommended_boxed_type));
        } else if v.raw_payload.is_empty() {
            squashed_variants_code.push(format!("    {},", v.name));
        } else {
            squashed_variants_code.push(format!("    {}({}),", v.name, v.raw_payload));
        }
    }

    let squashed_max = variants
        .iter()
        .map(|v| {
            if v.estimated_size_bytes > STACK_SQUASH_THRESHOLD_BYTES {
                8 // pointer size
            } else {
                v.estimated_size_bytes
            }
        })
        .max()
        .unwrap_or(0);

    let squashed_total = if is_enum {
        let with_disc = squashed_max + 8;
        (with_disc + 7) & !7
    } else {
        squashed_max
    };

    let saved_bytes = unboxed_total.saturating_sub(squashed_total);
    let saved_percent = if unboxed_total > 0 {
        format!(
            "{:.1}%",
            (saved_bytes as f64 / unboxed_total as f64) * 100.0
        )
    } else {
        "0.0%".to_string()
    };

    let squashed_code = if is_enum {
        format!(
            "#[derive(Debug)]\npub enum {} {{\n{}\n}}",
            name,
            squashed_variants_code.join("\n")
        )
    } else {
        format!(
            "// Struct squashing recommendation:\n// Wrap large fields (>{}B) in Box<T>",
            STACK_SQUASH_THRESHOLD_BYTES
        )
    };

    let static_assert = format!(
        "// Static compile-time assertion guarding against stack bloat\nconst _: () = assert!(std::mem::size_of::<{}>() <= {}, \"Type exceeds target stack budget\");",
        name,
        if squashed_total > 0 {
            squashed_total
        } else {
            STACK_SQUASH_THRESHOLD_BYTES
        }
    );

    let advisory = if !heavy_variants.is_empty() {
        format!(
            "CRITICAL: Found {} variant(s) exceeding the {}B threshold. In Tokio async loops or channel actors, every instance inflates the Future frame size by {}B across all socket state machines. Boxing these payloads squashes the footprint by {}.",
            heavy_variants.len(),
            STACK_SQUASH_THRESHOLD_BYTES,
            unboxed_total,
            saved_percent
        )
    } else {
        format!(
            "OPTIMAL: Type footprint ({}B) is within the safe <= {}B stack squashing ceiling. No boxing required. Note: in async fns, also drop large local buffers (e.g. Html/String) in scoped blocks before `.await` so they do not inflate the generated Future state machine.",
            unboxed_total, STACK_SQUASH_THRESHOLD_BYTES
        )
    };

    FutureSizeProfile {
        type_name: name,
        is_enum,
        unboxed_total_size_bytes: unboxed_total,
        squashed_size_bytes: squashed_total,
        memory_reduction_percent: saved_percent,
        heavy_variants,
        squashed_code_recommendation: squashed_code,
        static_assertion_snippet: static_assert,
        architectural_advisory: advisory,
    }
}

fn parse_variants_or_fields(code: &str) -> (String, bool, Vec<VariantMetrics>) {
    let mut type_name = "AnonymousType".to_string();
    let mut is_enum = true;
    let mut metrics = Vec::new();

    if let Some(pos) = code.find("enum ") {
        let after = &code[pos + 5..];
        let name = after
            .split(|c: char| c == '{' || c == '<' || c.is_whitespace())
            .find(|s| !s.is_empty())
            .unwrap_or("AnonymousEnum");
        type_name = name.to_string();
        is_enum = true;
    } else if let Some(pos) = code.find("struct ") {
        let after = &code[pos + 7..];
        let name = after
            .split(|c: char| c == '{' || c == '<' || c == ';' || c.is_whitespace())
            .find(|s| !s.is_empty())
            .unwrap_or("AnonymousStruct");
        type_name = name.to_string();
        is_enum = false;
    }

    let body = if let (Some(start), Some(end)) = (code.find('{'), code.rfind('}')) {
        if start < end {
            &code[start + 1..end]
        } else {
            code
        }
    } else {
        code
    };

    for line in split_declarations(body) {
        let line = line.trim();
        if line.is_empty() || line.starts_with("//") || line.starts_with("#[") {
            continue;
        }

        if is_enum {
            // Enum variant: VariantName(PayloadType) or VariantName { field: Type } or VariantName
            if let Some(paren_start) = line.find('(') {
                if let Some(paren_end) = line.rfind(')') {
                    let vname = line[..paren_start].trim().to_string();
                    let payload = line[paren_start + 1..paren_end].trim().to_string();
                    let est_size = estimate_type_size(&payload);
                    let requires_boxing = est_size > STACK_SQUASH_THRESHOLD_BYTES;
                    let boxed = if requires_boxing {
                        format!("Box<{payload}>")
                    } else {
                        payload.clone()
                    };
                    metrics.push(VariantMetrics {
                        name: vname,
                        raw_payload: payload,
                        estimated_size_bytes: est_size,
                        requires_boxing,
                        recommended_boxed_type: boxed,
                    });
                }
            } else {
                let vname = line.split_whitespace().next().unwrap_or("").to_string();
                if !vname.is_empty() {
                    metrics.push(VariantMetrics {
                        name: vname,
                        raw_payload: String::new(),
                        estimated_size_bytes: 0,
                        requires_boxing: false,
                        recommended_boxed_type: String::new(),
                    });
                }
            }
        } else if line.contains(':') {
            let parts: Vec<&str> = line.splitn(2, ':').collect();
            if parts.len() == 2 {
                let fname = parts[0].trim().trim_start_matches("pub").trim().to_string();
                let ftype = parts[1].trim().to_string();
                let est_size = estimate_type_size(&ftype);
                let requires_boxing = est_size > STACK_SQUASH_THRESHOLD_BYTES;
                let boxed = if requires_boxing {
                    format!("Box<{ftype}>")
                } else {
                    ftype.clone()
                };
                metrics.push(VariantMetrics {
                    name: fname,
                    raw_payload: ftype,
                    estimated_size_bytes: est_size,
                    requires_boxing,
                    recommended_boxed_type: boxed,
                });
            }
        }
    }

    (type_name, is_enum, metrics)
}

fn split_declarations(body: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut current = String::new();
    let mut paren_depth: usize = 0;
    let mut bracket_depth: usize = 0;
    let mut angle_depth: usize = 0;
    let mut brace_depth: usize = 0;

    for ch in body.chars() {
        match ch {
            '(' => paren_depth += 1,
            ')' => paren_depth = paren_depth.saturating_sub(1),
            '[' => bracket_depth += 1,
            ']' => bracket_depth = bracket_depth.saturating_sub(1),
            '<' => angle_depth += 1,
            '>' => angle_depth = angle_depth.saturating_sub(1),
            '{' => brace_depth += 1,
            '}' => brace_depth = brace_depth.saturating_sub(1),
            ',' | ';' | '\n'
                if paren_depth == 0
                    && bracket_depth == 0
                    && angle_depth == 0
                    && brace_depth == 0 =>
            {
                let trimmed = current.trim();
                if !trimmed.is_empty() {
                    items.push(trimmed.to_string());
                }
                current.clear();
                continue;
            }
            _ => {}
        }
        current.push(ch);
    }
    let trimmed = current.trim();
    if !trimmed.is_empty() {
        items.push(trimmed.to_string());
    }
    items
}

fn estimate_type_size(type_str: &str) -> usize {
    let t = type_str.trim();

    // Check for fixed arrays: [u8; 1024]
    if t.starts_with('[') && t.ends_with(']') {
        let inner = &t[1..t.len() - 1];
        if let Some((elem, count_str)) = inner.split_once(';') {
            let elem_size = estimate_type_size(elem.trim());
            if let Ok(count) = count_str.trim().parse::<usize>() {
                return elem_size * count;
            }
        }
    }

    match t {
        "u8" | "i8" | "bool" => 1,
        "u16" | "i16" => 2,
        "u32" | "i32" | "f32" | "char" => 4,
        "u64" | "i64" | "f64" | "usize" | "isize" => 8,
        "u128" | "i128" => 16,
        s if s.starts_with('&')
            || s.starts_with("Box<")
            || s.starts_with("Arc<")
            || s.starts_with("Rc<") =>
        {
            8
        }
        s if s.starts_with("String") => 24,
        s if s.starts_with("Vec<") => 24,
        s if s.starts_with("Cow<") => 32,
        s if s.starts_with("HashMap<") || s.starts_with("HashSet<") => 48,
        s if s.starts_with("Bytes") => 32,
        s if s.contains("LargePayload") || s.contains("Buffer") => 1024,
        _ => 24, // conservative default for standard composed structs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_profiles_bloated_enum() {
        let code = r#"
            pub enum ProtocolMessage {
                Ping,
                Pong,
                Chunk([u8; 2048]),
                SmallHeader(u32),
            }
        "#;
        let profile = profile_future_size(code);
        assert_eq!(profile.type_name, "ProtocolMessage");
        assert!(profile.is_enum);
        assert!(profile.unboxed_total_size_bytes >= 2048);
        assert_eq!(profile.heavy_variants.len(), 1);
        assert_eq!(profile.heavy_variants[0].name, "Chunk");
        assert!(profile.heavy_variants[0].requires_boxing);
        assert_eq!(
            profile.heavy_variants[0].recommended_boxed_type,
            "Box<[u8; 2048]>"
        );
        assert!(profile.squashed_size_bytes <= 24);
        assert!(profile.static_assertion_snippet.contains("ProtocolMessage"));
    }

    #[test]
    fn test_profiles_lean_enum() {
        let code = r#"
            pub enum LeanEvent {
                Start(u64),
                Stop,
            }
        "#;
        let profile = profile_future_size(code);
        assert!(profile.heavy_variants.is_empty());
        assert!(profile.unboxed_total_size_bytes <= STACK_SQUASH_THRESHOLD_BYTES);
    }
}
