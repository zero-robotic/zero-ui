use crate::api::widget::AnimationUpdate;
use crate::tree::{Tree, TreeError};
use core::time::Duration;

impl Tree {
    /// Advances current widgets only, without retaining removed-node callbacks.
    /// Caller supplies monotonic elapsed time; this never reads a system clock.
    pub fn advance_animations(&mut self, elapsed: Duration) -> Result<AnimationUpdate, TreeError> {
        self.advance_animation_frame(elapsed, &mut alloc::vec::Vec::new(), false)
    }
    pub fn advance_animations_with_actions(
        &mut self,
        elapsed: Duration,
        actions: &mut alloc::vec::Vec<crate::api::action::ActionEvent>,
    ) -> Result<AnimationUpdate, TreeError> {
        self.advance_animation_frame(elapsed, actions, true)
    }
    fn advance_animation_frame(
        &mut self,
        elapsed: Duration,
        actions: &mut alloc::vec::Vec<crate::api::action::ActionEvent>,
        emit_actions: bool,
    ) -> Result<AnimationUpdate, TreeError> {
        let mut update = AnimationUpdate::default();
        let mut emitted = alloc::vec::Vec::new();
        let mut changes = alloc::vec::Vec::new();
        let mut error = None;
        for &id in &self.animation_nodes {
            let node = self.nodes.get_mut(&id).expect("mounted animator");
            let mut pending = alloc::vec::Vec::new();
            let frame = if emit_actions {
                node.widget.animate_with_actions(elapsed, &mut pending)
            } else {
                node.widget.animate(elapsed)
            };
            emitted.extend(
                pending
                    .into_iter()
                    .map(|action| crate::api::action::ActionEvent { source: id, action }),
            );
            if frame.invalidation != crate::api::widget::Invalidation::None {
                changes.push((id, frame.invalidation));
            }
            update.invalidation = update.invalidation.max(frame.invalidation);
            if let Some(deadline) = frame.next_frame {
                if deadline <= elapsed {
                    error = Some(TreeError::InvalidAnimationDeadline(id));
                    break;
                }
                update.next_frame =
                    Some(update.next_frame.map_or(deadline, |old| old.min(deadline)));
            }
        }
        for (id, change) in changes {
            self.invalidate_node(id, change);
        }
        if let Some(error) = error {
            return Err(error);
        }
        actions.extend(emitted);
        Ok(update)
    }
}
