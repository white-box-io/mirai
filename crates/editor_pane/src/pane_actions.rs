//! Action handlers for the daily-coding commands (folding, brackets, bookmarks, ...), kept out of pane_render.rs.

use super::*;
use fold_commands::FoldCommand;

impl EditorPane {
    pub(super) fn with_daily_actions(&self, body: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        body.on_action(cx.listener(|this, _: &crate::Fold, _, cx| this.run_fold_command(FoldCommand::Fold, cx)))
            .on_action(cx.listener(|this, _: &crate::Unfold, _, cx| this.run_fold_command(FoldCommand::Unfold, cx)))
            .on_action(cx.listener(|this, _: &crate::FoldRecursively, _, cx| this.run_fold_command(FoldCommand::FoldRecursively, cx)))
            .on_action(cx.listener(|this, _: &crate::UnfoldRecursively, _, cx| this.run_fold_command(FoldCommand::UnfoldRecursively, cx)))
            .on_action(cx.listener(|this, _: &crate::FoldAll, _, cx| this.run_fold_command(FoldCommand::FoldAll, cx)))
            .on_action(cx.listener(|this, _: &crate::UnfoldAll, _, cx| this.run_fold_command(FoldCommand::UnfoldAll, cx)))
            .on_action(cx.listener(|this, _: &crate::FoldLevel1, _, cx| this.run_fold_command(FoldCommand::Level(1), cx)))
            .on_action(cx.listener(|this, _: &crate::FoldLevel2, _, cx| this.run_fold_command(FoldCommand::Level(2), cx)))
            .on_action(cx.listener(|this, _: &crate::FoldLevel3, _, cx| this.run_fold_command(FoldCommand::Level(3), cx)))
            .on_action(cx.listener(|this, _: &crate::FoldLevel4, _, cx| this.run_fold_command(FoldCommand::Level(4), cx)))
            .on_action(cx.listener(|this, _: &crate::FoldLevel5, _, cx| this.run_fold_command(FoldCommand::Level(5), cx)))
            .on_action(cx.listener(|this, _: &crate::GoToBracket, _, cx| this.go_to_bracket(false, cx)))
            .on_action(cx.listener(|this, _: &crate::SelectToBracket, _, cx| this.go_to_bracket(true, cx)))
            .on_action(cx.listener(|this, _: &crate::FormatSelection, window, cx| this.format_selection(window, cx)))
            .capture_action(cx.listener(Self::format_after_paste))
            .on_action(cx.listener(|this, _: &crate::WrapWithAbbreviation, window, cx| this.start_wrap_with_abbreviation(window, cx)))
            .on_action(cx.listener(|this, _: &crate::ToggleBookmark, _, cx| this.toggle_bookmark(cx)))
            .on_action(cx.listener(|this, _: &crate::NextBookmark, _, cx| this.jump_to_bookmark(true, cx)))
            .on_action(cx.listener(|this, _: &crate::PreviousBookmark, _, cx| this.jump_to_bookmark(false, cx)))
            .on_action(cx.listener(|this, _: &crate::ClearBookmarks, _, cx| this.clear_bookmarks(cx)))
            .on_action(cx.listener(|this, _: &crate::PeekDefinition, window, cx| this.peek_definition(window, cx)))
            .on_action(cx.listener(|this, _: &crate::RunSql, _, cx| this.run_sql(cx)))
            .on_action(cx.listener(|this, _: &crate::ShowChangesInline, window, cx| this.show_changes_inline(window, cx)))
            .capture_action(cx.listener(Self::run_sql_on_ctrl_enter))
    }
}
