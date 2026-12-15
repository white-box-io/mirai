// Mirai's own code.
//! VS Code command ids a keybindings.json copied from VS Code may use, and the Mirai command each one means.

const ALIASES: &[(&str, &str)] = &[
    ("workbench.action.quickOpen", "mirai.openFileFinder"),
    ("workbench.action.showCommands", "mirai.openCommandPalette"),
    ("workbench.action.files.save", "mirai.saveFile"),
    ("workbench.action.tasks.runTask", "mirai.runTask"),
    ("workbench.action.tasks.build", "mirai.runBuildTask"),
    ("workbench.action.tasks.terminate", "mirai.stopTask"),
    ("workbench.action.closeActiveEditor", "mirai.closeFile"),
    ("workbench.action.reopenClosedEditor", "mirai.reopenClosedTab"),
    ("workbench.action.gotoLine", "mirai.goToLine"),
    ("editor.action.revealDefinition", "mirai.goToDefinitionAtCursor"),
    ("editor.action.goToDeclaration", "mirai.goToDefinitionAtCursor"),
    ("editor.action.goToReferences", "mirai.findReferences"),
    ("references-view.findReferences", "mirai.findReferences"),
    ("editor.action.referenceSearch.trigger", "mirai.findReferences"),
    ("editor.action.rename", "mirai.renameSymbol"),
    ("editor.action.quickFix", "mirai.quickFix"),
    ("editor.action.formatDocument", "mirai.formatDocument"),
    ("workbench.action.findInFiles", "mirai.focusProjectSearch"),
    ("workbench.view.search", "mirai.focusProjectSearch"),
    ("workbench.action.replaceInFiles", "mirai.projectReplace"),
    ("workbench.action.gotoSymbol", "mirai.goToSymbol"),
    ("outline.focus", "mirai.toggleOutline"),
    ("workbench.actions.view.problems", "mirai.toggleProblems"),
    ("workbench.action.toggleSidebarVisibility", "mirai.toggleSidebar"),
    ("workbench.view.explorer", "mirai.toggleProjectPanel"),
    ("workbench.view.extensions", "mirai.openExtensions"),
    ("workbench.action.openSettings", "mirai.openSettings"),
    ("workbench.action.openSettings2", "mirai.openSettings"),
    ("workbench.action.openGlobalKeybindings", "mirai.showShortcuts"),
    ("workbench.action.openGlobalKeybindingsFile", "mirai.openKeybindingsFile"),
    ("workbench.action.splitEditor", "mirai.toggleSplit"),
    ("workbench.action.splitEditorRight", "mirai.toggleSplit"),
    ("workbench.action.splitEditorDown", "mirai.splitDown"),
    ("workbench.action.togglePanel", "mirai.toggleClaudePanel"),
    ("workbench.action.terminal.toggleTerminal", "mirai.toggleClaudePanel"),
    ("workbench.action.openRecent", "mirai.openRecentProjects"),
    ("workbench.action.quickSwitchWindow", "mirai.openRecentProjects"),
    ("workbench.action.quickOpenNavigateNextInEditorPicker", "mirai.cycleRecentFile"),
    ("workbench.action.openNextRecentlyUsedEditorInGroup", "mirai.cycleRecentFile"),
    ("workbench.action.toggleLightDarkThemes", "mirai.toggleTheme"),
    ("workbench.action.toggleTheme", "mirai.toggleTheme"),
];

/// The Mirai command id for a VS Code command id, if Mirai has one.
pub fn mirai_command_for_vscode(id: &str) -> Option<&'static str> {
    ALIASES.iter().find(|(vscode, _)| *vscode == id).map(|(_, mirai)| *mirai)
}

/// Every VS Code id Mirai understands, with its Mirai command.
pub fn all() -> &'static [(&'static str, &'static str)] {
    ALIASES
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_vscode_commands_map() {
        assert_eq!(mirai_command_for_vscode("workbench.action.quickOpen"), Some("mirai.openFileFinder"));
        assert_eq!(mirai_command_for_vscode("workbench.action.showCommands"), Some("mirai.openCommandPalette"));
        assert_eq!(mirai_command_for_vscode("editor.action.rename"), Some("mirai.renameSymbol"));
        assert_eq!(mirai_command_for_vscode("mirai.saveFile"), None);
        assert_eq!(mirai_command_for_vscode("workbench.action.unknown"), None);
    }

    #[test]
    fn each_vscode_id_is_listed_once() {
        let mut ids: Vec<&str> = all().iter().map(|(vscode, _)| *vscode).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), all().len());
    }
}
