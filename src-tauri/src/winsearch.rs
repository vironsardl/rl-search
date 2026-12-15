//! Text inside files, through the Windows Search index (ADO, late bound).

use windows::core::{BSTR, GUID, HSTRING, PCWSTR};
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VARIANT;

use crate::shell::init_com;

const LOCALE: u32 = 0x0400;

unsafe fn invoke(obj: &IDispatch, name: &str, flags: DISPATCH_FLAGS, mut args: Vec<VARIANT>) -> windows::core::Result<VARIANT> {
    let name = HSTRING::from(name);
    let names = [PCWSTR(name.as_ptr())];
    let mut id = 0;
    obj.GetIDsOfNames(&GUID::zeroed(), names.as_ptr(), 1, LOCALE, &mut id)?;
    args.reverse(); // COM takes arguments last first.
    let params = DISPPARAMS {
        rgvarg: args.as_mut_ptr(),
        cArgs: args.len() as u32,
        ..Default::default()
    };
    let mut result = VARIANT::default();
    obj.Invoke(id, &GUID::zeroed(), LOCALE, flags, &params, Some(&mut result), None, None)?;
    Ok(result)
}

unsafe fn get(obj: &IDispatch, name: &str, args: Vec<VARIANT>) -> windows::core::Result<VARIANT> {
    invoke(obj, name, DISPATCH_PROPERTYGET | DISPATCH_METHOD, args)
}

fn object(v: VARIANT) -> windows::core::Result<IDispatch> {
    IDispatch::try_from(&v)
}

/// Keep only characters that are safe inside the SQL string literal.
fn clean(word: &str) -> String {
    word.chars().filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.')).collect()
}

fn statement(query: &str) -> Option<String> {
    let terms: Vec<String> = query
        .split_whitespace()
        .map(clean)
        .filter(|w| w.chars().count() >= 2)
        .map(|w| format!("\"{w}*\""))
        .collect();
    (!terms.is_empty()).then(|| {
        format!(
            "SELECT TOP 20 System.ItemPathDisplay FROM SystemIndex \
             WHERE SCOPE='file:' AND CONTAINS(System.Search.Contents, '{}') \
             ORDER BY System.DateModified DESC",
            terms.join(" AND ")
        )
    })
}

fn run(sql: &str) -> windows::core::Result<Vec<String>> {
    init_com();
    unsafe {
        let class = CLSIDFromProgID(&HSTRING::from("ADODB.Connection"))?;
        let connection: IDispatch = CoCreateInstance(&class, None, CLSCTX_INPROC_SERVER)?;
        invoke(
            &connection,
            "Open",
            DISPATCH_METHOD,
            vec![VARIANT::from(BSTR::from(
                "Provider=Search.CollatorDSO;Extended Properties='Application=Windows';",
            ))],
        )?;
        let records = object(invoke(&connection, "Execute", DISPATCH_METHOD, vec![VARIANT::from(BSTR::from(sql))])?)?;
        let mut paths = Vec::new();
        while !bool::try_from(&get(&records, "EOF", vec![])?)? && paths.len() < 20 {
            let fields = object(get(&records, "Fields", vec![])?)?;
            let field = object(get(&fields, "Item", vec![VARIANT::from(0i32)])?)?;
            let value = get(&field, "Value", vec![])?;
            if let Ok(path) = BSTR::try_from(&value) {
                paths.push(path.to_string());
            }
            invoke(&records, "MoveNext", DISPATCH_METHOD, vec![])?;
        }
        let _ = invoke(&connection, "Close", DISPATCH_METHOD, vec![]);
        Ok(paths)
    }
}

/// Paths of indexed files whose text contains every word of `query`.
pub fn search(query: &str) -> Result<Vec<String>, String> {
    match statement(query) {
        Some(sql) => run(&sql).map_err(|e| e.message()),
        None => Ok(Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statement_is_escaped() {
        let sql = statement("o'brien \"x\") OR 1 report").unwrap();
        assert!(sql.contains("'\"obrien*\" AND \"OR*\" AND \"report*\"'"), "{sql}");
        assert_eq!(statement("a ' %"), None);
    }

    #[test]
    fn index_answers() {
        // Needs the Windows Search service; any result list, even empty, is fine.
        // CI runners do not run that service.
        if std::env::var_os("CI").is_some() {
            return;
        }
        search("windows").expect("Windows Search query failed");
    }
}
