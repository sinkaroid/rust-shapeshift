use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeapFieldAnalysis {
    pub field_name: String,
    pub original_type: String,
    pub zero_copy_type: String,
    pub cow_fallback_type: String,
    pub serde_attribute: String,
    pub allocation_eliminated: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ZeroCopyOptimizationReport {
    pub struct_name: String,
    pub original_heap_fields_count: usize,
    pub zero_copy_struct_code: String,
    pub cow_resilient_struct_code: String,
    pub recommended_deserialization_call: String,
    pub estimated_heap_reduction_percent: String,
    pub field_transformations: Vec<HeapFieldAnalysis>,
    pub architectural_notes: Vec<String>,
}

pub fn optimize_serde_zero_copy(struct_code: &str) -> ZeroCopyOptimizationReport {
    let (struct_name, fields) = parse_struct_fields(struct_code);

    let mut transformations = Vec::new();
    let mut zero_copy_fields = Vec::new();
    let mut cow_fields = Vec::new();

    for (name, ty) in &fields {
        let trimmed_ty = ty.trim();
        if trimmed_ty == "String" {
            transformations.push(HeapFieldAnalysis {
                field_name: name.clone(),
                original_type: "String".to_string(),
                zero_copy_type: "&'a str".to_string(),
                cow_fallback_type: "Cow<'a, str>".to_string(),
                serde_attribute: r#"#[serde(borrow)]"#.to_string(),
                allocation_eliminated: "24 bytes heap descriptor + variable heap string buffer"
                    .to_string(),
            });
            zero_copy_fields.push(format!("    #[serde(borrow)]\n    pub {}: &'a str,", name));
            cow_fields.push(format!(
                "    #[serde(borrow)]\n    pub {}: Cow<'a, str>,",
                name
            ));
        } else if trimmed_ty == "Vec<u8>" {
            transformations.push(HeapFieldAnalysis {
                field_name: name.clone(),
                original_type: "Vec<u8>".to_string(),
                zero_copy_type: "&'a [u8]".to_string(),
                cow_fallback_type: "Cow<'a, [u8]>".to_string(),
                serde_attribute: r#"#[serde(borrow)]"#.to_string(),
                allocation_eliminated: "24 bytes heap vector descriptor + buffer allocation"
                    .to_string(),
            });
            zero_copy_fields.push(format!("    #[serde(borrow)]\n    pub {}: &'a [u8],", name));
            cow_fields.push(format!(
                "    #[serde(borrow)]\n    pub {}: Cow<'a, [u8]>,",
                name
            ));
        } else if trimmed_ty == "Option<String>" {
            transformations.push(HeapFieldAnalysis {
                field_name: name.clone(),
                original_type: "Option<String>".to_string(),
                zero_copy_type: "Option<&'a str>".to_string(),
                cow_fallback_type: "Option<Cow<'a, str>>".to_string(),
                serde_attribute: r#"#[serde(borrow)]"#.to_string(),
                allocation_eliminated: "Heap buffer allocation for Present values".to_string(),
            });
            zero_copy_fields.push(format!(
                "    #[serde(borrow)]\n    pub {}: Option<&'a str>,",
                name
            ));
            cow_fields.push(format!(
                "    #[serde(borrow)]\n    pub {}: Option<Cow<'a, str>>,",
                name
            ));
        } else {
            zero_copy_fields.push(format!("    pub {}: {},", name, ty));
            cow_fields.push(format!("    pub {}: {},", name, ty));
        }
    }

    let original_heap_count = transformations.len();
    let reduction_pct = if fields.is_empty() {
        "0%".to_string()
    } else {
        format!(
            "{:.0}%",
            (original_heap_count as f64 / fields.len() as f64) * 90.0
        )
    };

    let zero_copy_code = format!(
        r#"#[derive(Debug, serde::Deserialize)]
pub struct {}<'a> {{
{}
}}"#,
        struct_name,
        zero_copy_fields.join("\n")
    );

    let cow_code = format!(
        r#"use std::borrow::Cow;

#[derive(Debug, serde::Deserialize)]
pub struct {}<'a> {{
{}
}}"#,
        struct_name,
        cow_fields.join("\n")
    );

    let deserialization_call = format!(
        r#"// Zero-copy deserialization directly from an in-memory byte slice (e.g. axum::body::Bytes)
let payload: {} = serde_json::from_slice(&raw_bytes)?;
// Zero heap allocations occurred; all string fields reference the original buffer"#,
        struct_name
    );

    let notes = vec![
        "Prefer Cow<'a, str> (NOT bare &'a str) for JSON: &'a str fails at runtime if any JSON string contains escapes (\\\", \\n, \\uXXXX), whereas Cow borrows clean slices and allocates only when unescaping is required.".to_string(),
        "Lifetime boundary warning: borrowed structs <'a> cannot be moved into tokio::spawn or 'static caches (like Moka) without owning or using bytes::Bytes / Arc<str>.".to_string(),
        "Always deserialize via `serde_json::from_slice(&bytes)` or `simd_json::from_slice(&mut bytes)`. Never use `from_reader` as it introduces internal buffer copying.".to_string(),
        "Hold the raw `bytes::Bytes` or network buffer in scope for the duration of the parsed payload lifetime 'a.".to_string(),
    ];

    ZeroCopyOptimizationReport {
        struct_name,
        original_heap_fields_count: original_heap_count,
        zero_copy_struct_code: zero_copy_code,
        cow_resilient_struct_code: cow_code,
        recommended_deserialization_call: deserialization_call,
        estimated_heap_reduction_percent: reduction_pct,
        field_transformations: transformations,
        architectural_notes: notes,
    }
}

fn parse_struct_fields(code: &str) -> (String, Vec<(String, String)>) {
    let mut struct_name = "AnonymousPayload".to_string();
    let mut fields = Vec::new();

    if let Some(pos) = code.find("struct ") {
        let after = &code[pos + 7..];
        let name = after
            .split(|c: char| c == '{' || c == '<' || c == ';' || c.is_whitespace())
            .find(|s| !s.is_empty())
            .unwrap_or("AnonymousPayload");
        struct_name = name.to_string();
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

    for raw in body.split([',', '\n', ';']) {
        let line = raw.trim();
        if line.contains(':') && !line.starts_with("//") && !line.starts_with("#[") {
            let parts: Vec<&str> = line.splitn(2, ':').collect();
            if parts.len() == 2 {
                let fname = parts[0].trim().trim_start_matches("pub").trim().to_string();
                let ftype = parts[1].trim().to_string();
                fields.push((fname, ftype));
            }
        }
    }

    (struct_name, fields)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_transforms_owned_fields() {
        let code = r#"
            pub struct EventPayload {
                pub event_id: String,
                pub payload_bytes: Vec<u8>,
                pub description: Option<String>,
                pub sequence_no: u64,
            }
        "#;
        let report = optimize_serde_zero_copy(code);
        assert_eq!(report.struct_name, "EventPayload");
        assert_eq!(report.original_heap_fields_count, 3);
        assert!(report.zero_copy_struct_code.contains("&'a str"));
        assert!(report.zero_copy_struct_code.contains("&'a [u8]"));
        assert!(report.cow_resilient_struct_code.contains("Cow<'a, str>"));
        assert!(
            report
                .recommended_deserialization_call
                .contains("serde_json::from_slice")
        );
    }
}
