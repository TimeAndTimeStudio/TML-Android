//! Settings' No AI switch (`horizon_core::no_ai`, shared with the game): on hides and turns
//! off every AI feature (agent control of the launcher and the game, and horizon-ctl).
use super::*;

impl Launcher {
    /// The No AI row: always shown, so it can be turned off again.
    pub(crate) fn no_ai_row(&mut self, n: usize, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let on = backend::no_ai();
        let toggle =
            switch("no-ai", on, &t).on_click(cx.listener(move |_this, _: &ClickEvent, _, cx| {
                let _ = backend::set_no_ai(!on);
                cx.notify();
            }));
        index_row(
            n,
            tr("No AI"),
            Some(
                div()
                    .child(tr(if on {
                        "On: every AI feature is hidden and off. The game opens no control socket, and horizon-ctl refuses."
                    } else {
                        "Hides and turns off every AI feature: agent control of the launcher and the game, and horizon-ctl."
                    }))
                    .into_any_element(),
            ),
            Some(toggle.into_any_element()),
            &t,
        )
    }
}
