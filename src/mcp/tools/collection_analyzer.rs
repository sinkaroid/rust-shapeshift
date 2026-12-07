use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct CollectionFinding {
    pub field_or_type: String,
    pub detected_type: String,
    pub overhead_source: String,
    pub recommended_type: String,
    pub crate_dependency: Option<String>,
    pub memory_impact: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CollectionAnalysisReport {
    pub findings_count: usize,
    pub estimated_heap_savings_pct: usize,
    pub findings: Vec<CollectionFinding>,
    pub pros_cons: Vec<String>,
    pub general_recommendations: Vec<String>,
    pub refactored_code_preview: String,
}

pub fn analyze_collection_overhead(code_snippet: &str) -> CollectionAnalysisReport {
    let mut findings = Vec::new();
    let mut refactored_code = code_snippet.to_string();

    // 1. Analyze String usage
    if code_snippet.contains("String") {
        findings.push(CollectionFinding {
            field_or_type: "String".to_string(),
            detected_type: "String (24B stack: ptr, cap, len + heap pointer)".to_string(),
            overhead_source: "Allocates separate heap memory even for short strings (e.g. IDs, enums, status codes).".to_string(),
            recommended_type: "compact_str::CompactString or Box<str>".to_string(),
            crate_dependency: Some("compact_str = \"0.8\"".to_string()),
            memory_impact: "CompactString inlines up to 24 bytes directly on the stack (0 heap allocations). Box<str> trims unused capacity pointer (saves 8 bytes per struct).".to_string(),
        });

        // Simple pattern replacement suggestion in preview
        refactored_code = refactored_code.replace(": String", ": CompactString");
    }

    // 2. Analyze Vec<T> usage
    if code_snippet.contains("Vec<") {
        findings.push(CollectionFinding {
            field_or_type: "Vec<T>".to_string(),
            detected_type: "Vec<T> (24B stack: ptr, cap, len)".to_string(),
            overhead_source: "Retains reserved capacity over-allocation after population, wasting 8B stack + heap overhead.".to_string(),
            recommended_type: "Box<[T]> (immutable) or SmallVec<[T; N]> (small lists)".to_string(),
            crate_dependency: Some("smallvec = \"1.13\"".to_string()),
            memory_impact: "Box<[T]> eliminates capacity word (16B stack), and SmallVec avoids heap allocation entirely for <= N elements.".to_string(),
        });
    }

    // 3. Analyze HashMap / HashSet
    if code_snippet.contains("HashMap<") || code_snippet.contains("HashSet<") {
        findings.push(CollectionFinding {
            field_or_type: "std::collections::HashMap / HashSet".to_string(),
            detected_type: "std::collections::HashMap (SipHash-1-3)".to_string(),
            overhead_source: "Cryptographically secure SipHash algorithm introduces 2x-3x hashing CPU latency tax for non-adversarial keys.".to_string(),
            recommended_type: "ahash::AHashMap or rustc_hash::FxHashMap".to_string(),
            crate_dependency: Some("ahash = \"0.8\" or rustc-hash = \"2.1\"".to_string()),
            memory_impact: "2x-4x faster lookups, reduced memory overhead per bucket, and lower CPU cache footprint.".to_string(),
        });

        refactored_code = refactored_code.replace("HashMap<", "AHashMap<");
        refactored_code = refactored_code.replace("HashSet<", "AHashSet<");
    }

    // 4. Analyze dynamic string regexes or unbounded structures
    if code_snippet.contains("Regex::new(") {
        findings.push(CollectionFinding {
            field_or_type: "Regex::new".to_string(),
            detected_type: "Dynamic regex recompilation".to_string(),
            overhead_source: "Recompiling regex inside functions allocates DFA/NFA AST structures on heap on every call.".to_string(),
            recommended_type: "static RE: std::sync::LazyLock<Option<Regex>> (or compile-time lazy_regex!)".to_string(),
            crate_dependency: None,
            memory_impact: "Compiles pattern exactly once at startup; 0 allocations per evaluation.".to_string(),
        });
    }

    let estimated_heap_savings = match findings.len() {
        0 => 0,
        1 => 25,
        2 => 45,
        _ => 60,
    };

    let mut pros_cons = Vec::new();
    let mut general_recommendations = Vec::new();
    if findings.is_empty() {
        general_recommendations.push(
            "No obvious heavy collection anti-patterns detected in the provided snippet."
                .to_string(),
        );
    } else {
        if code_snippet.contains("HashMap<") || code_snippet.contains("HashSet<") {
            pros_cons.push(
                "HashMap -> AHashMap/FxHashMap: PRO = 2x-4x faster lookups; CON = FxHash is NOT HashDoS-resistant—keep SipHash (std::collections::HashMap) when keys come from untrusted public input.".to_string(),
            );
        }
        if code_snippet.contains("String") {
            pros_cons.push(
                "String -> CompactString/Box<str>: PRO = avoids heap allocs on short strings (<=24B); CON = adds crate type to public APIs and is unnecessary for cold config or once-per-request JSON responses.".to_string(),
            );
        }
        general_recommendations.push("Apply collection substitutions on high-volume / hot-path structs first; keep standard `String` / `Vec` in cold config or simple public APIs.".to_string());
    }

    CollectionAnalysisReport {
        findings_count: findings.len(),
        estimated_heap_savings_pct: estimated_heap_savings,
        findings,
        pros_cons,
        general_recommendations,
        refactored_code_preview: refactored_code,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detects_string_and_vec_overhead() {
        let snippet = r#"
            pub struct UserPayload {
                pub id: String,
                pub tags: Vec<String>,
                pub metadata: std::collections::HashMap<String, String>,
            }
        "#;

        let report = analyze_collection_overhead(snippet);
        assert_eq!(report.findings_count, 3);
        assert!(report.estimated_heap_savings_pct >= 50);
        assert!(report.refactored_code_preview.contains("CompactString"));
        assert!(report.refactored_code_preview.contains("AHashMap"));
    }
}
