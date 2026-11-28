# Plugins and SAP

Plugins teach RepoTailor about file formats: how to diff them and how to merge them. They are WebAssembly modules that run in a sandbox with no file, network or clock access, and a budget of computing time. If a plugin fails, RepoTailor falls back to the plain line diff and says so.

## Bundled plugins

All are on by default, and you can switch each one off in *Settings, Plugins*.

- **structure**: structural diff for JSON, YAML, XML, CSV and TOML. Formatting changes and moved blocks do not drown out the real change.
- **lockfile**: resolves conflicts in lockfiles by entry instead of by line.
- **sap**: diffs for SAP development files, below.

## SAP files

The `sap` plugin reads what SAP developers keep in Git:

| Files | What you see |
| --- | --- |
| CDS (`*.cds`) | namespaces, entities, types, aspects, services, extensions, elements, annotations, associations and compositions as a tree; pure reformatting and moved elements are labelled as such |
| SAPUI5 views (`*.view.xml`, `*.fragment.xml`) | the control tree, addressed by `id`, with changed attributes and bindings, namespaces resolved, formatting ignored |
| Resource bundles (`i18n*.properties`) | per key: added, removed, changed, moved; unicode escapes and continuation lines handled |
| abapGit (`*.<type>.xml`, `*.abap`) | object metadata as a structure with readable names; ABAP source as blocks (`CLASS`, `METHOD`, `FORM`, `FUNCTION`, `MODULE`) with keyword-case and pretty-printer changes labelled as reformatting |

For these files the *Structure* view is the default; *Lines* is one click away. Where several differs match a file, the more specific one wins (`*.view.xml` before `*.xml`).

## Third-party plugins

The plugin API is documented in the repository (`crates/rpt-plugins/API.md`), with a Rust SDK, `rpt-plugin-sdk`. Put a plugin in the plugin folder of your configuration and it appears in *Settings, Plugins*. Name third-party plugins so it is clear they are third-party (see `TRADEMARKS.md`).
