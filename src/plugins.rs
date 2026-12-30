//! User functions written in Rhai: every `fn` in ~/.config/calcpad/plugins/*.rhai can be called from a sheet.

use crate::engine::value::{Res, Value};
use rhai::{module_resolvers::DummyModuleResolver, Dynamic, Engine, Scope, AST};
use std::collections::BTreeMap;
use std::path::Path;

pub struct Plugin {
    pub name: String,
    pub enabled: bool,
    /// Functions on success, otherwise what went wrong.
    pub status: Result<Vec<String>, String>,
}

pub struct Plugins {
    engine: Engine,
    functions: BTreeMap<String, AST>,
    pub list: Vec<Plugin>,
}

impl Plugins {
    /// Loads all scripts in `dir`. `disabled` holds file names without the extension.
    pub fn load(dir: &Path, disabled: &[String]) -> Self {
        let mut engine = Engine::new();
        // Scripts only calculate: they can't import files, and runaway loops are cut off.
        engine.set_module_resolver(DummyModuleResolver::new());
        engine.disable_symbol("eval");
        engine.on_print(|_| {});
        engine.on_debug(|_, _, _| {});
        engine.set_max_operations(200_000);
        engine.set_max_call_levels(32);
        engine.set_max_expr_depths(64, 32);
        engine.set_max_string_size(10_000);
        engine.set_max_array_size(10_000);
        engine.set_max_map_size(1_000);

        let mut files: Vec<_> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .filter_map(|e| Some(e.ok()?.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "rhai"))
            .collect();
        files.sort();
        let mut functions = BTreeMap::new();
        let mut list = Vec::new();
        for path in files {
            let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let enabled = !disabled.contains(&name);
            let source = std::fs::read_to_string(&path).map_err(|e| e.to_string());
            let status = source.and_then(|s| engine.compile(s).map_err(|e| e.to_string())).map(|ast| {
                let names: Vec<String> = ast.iter_functions().map(|f| f.name.to_string()).collect();
                if enabled {
                    // Only the functions are kept; top-level statements never run.
                    let ast = ast.clone_functions_only();
                    functions.extend(names.iter().map(|n| (n.clone(), ast.clone())));
                }
                names
            });
            list.push(Plugin { name, enabled, status });
        }
        Plugins { engine, functions, list }
    }

    pub fn has(&self, name: &str) -> bool {
        self.functions.contains_key(name)
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.functions.keys().map(String::as_str)
    }

    pub fn call(&self, name: &str, args: &[f64]) -> Res {
        let ast = self.functions.get(name).ok_or(format!("unknown function '{name}'"))?;
        let args: Vec<Dynamic> = args.iter().map(|n| Dynamic::from_float(*n)).collect();
        let options = rhai::CallFnOptions::new().eval_ast(false);
        let out: Dynamic = self
            .engine
            .call_fn_with_options(options, &mut Scope::new(), ast, name, args)
            .map_err(|e| format!("{name}(): {}", e.to_string().lines().next().unwrap_or("failed")))?;
        if let Ok(n) = out.as_float() {
            Ok(Value::Num(n))
        } else if let Ok(n) = out.as_int() {
            Ok(Value::Num(n as f64))
        } else if out.is_string() {
            Ok(Value::Text(out.to_string()))
        } else {
            Err(format!("{name}() must return a number or text"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugins_run_and_fail_safely() {
        let dir = std::env::temp_dir().join(format!("calcpad-plugins-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ok.rhai"), "fn twice(x) { x * 2 }\nfn hi() { \"hi\" }").unwrap();
        std::fs::write(dir.join("endless.rhai"), "fn spin() { loop {} }").unwrap();
        std::fs::write(dir.join("broken.rhai"), "fn oops( {").unwrap();
        std::fs::write(dir.join("off.rhai"), "fn hidden() { 1 }").unwrap();
        std::fs::write(dir.join("sneaky.rhai"), "fn load() { import \"ok\" as o; 1 }").unwrap();
        let p = Plugins::load(&dir, &["off".into()]);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(p.call("twice", &[4.0]), Ok(Value::Num(8.0)));
        assert_eq!(p.call("hi", &[]), Ok(Value::Text("hi".into())));
        assert!(p.call("spin", &[]).is_err());
        assert!(p.call("load", &[]).is_err());
        assert!(p.call("twice", &[]).is_err());
        assert!(!p.has("hidden"));
        assert!(p.list.iter().any(|x| x.name == "broken" && x.status.is_err()));
    }
}
