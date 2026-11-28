# SAP Community blog post

**Title:** Reading CDS, UI5 views and abapGit diffs the way you think about them: RepoTailor 1.0

**Tags:** SAP Business Technology Platform, SAP Cloud Application Programming Model, SAPUI5, ABAP Development, abapGit, git

**Body:**

If you work on CAP, SAPUI5 or abapGit projects, you know the code review problem: a reformatted CDS file, a moved control in a view or an i18n file that was sorted differently, and the line diff is a wall of red and green.

RepoTailor is a free, open source Git client for macOS and Windows (Apache 2.0, no account, no telemetry). Version 1.0 ships a plugin for the file types SAP developers keep in Git:

- **CDS** (`*.cds`): entities, types, aspects, services, extensions, elements, annotations, associations and compositions as a tree. A pure reformat is labelled as such, and a moved element is shown as moved, not as a delete and an add.
- **SAPUI5 views and fragments** (`*.view.xml`, `*.fragment.xml`): the control tree addressed by `id`, with changed attributes and bindings. Namespace prefixes are resolved and formatting is ignored.
- **i18n bundles** (`i18n*.properties`): per key added, removed, changed or moved, with unicode escapes and continuation lines handled.
- **abapGit**: object metadata (`*.<type>.xml`) as a structure with readable names, and ABAP source as blocks (`CLASS`, `METHOD`, `FORM`, `FUNCTION`, `MODULE`). Keyword case and pretty printer changes are labelled as reformatting.

For these files the structure view is the default, and the plain line diff is one click away. The plugin runs as a WebAssembly module in a sandbox, so it cannot touch your files or the network.

Beyond that, RepoTailor gives you undo for every Git action, a time machine for uncommitted work, a dry run before you rewrite history, and a conflict radar for long-lived branches. There is a command line (`repotailor`) and a read-only MCP server, so an AI assistant can read your repository without being able to change it.

Try it: https://repotailor.com (macOS: `brew install --cask clouddnagmbh/tap/repotailor`, Windows: `winget install CloudDNA.RepoTailor`). The source is on GitHub: https://github.com/clouddnagmbh/repotailor. The plugin API is documented, so the diffs for more SAP object types can be added by the community.

I would like to know which SAP repository layouts you work with and where the diff still does not match how you read the code.
