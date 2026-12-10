use super::*;
use cache_core::engine::authority::AuthorityTransitionWire;

#[wasm_bindgen]
impl CacheEngine {
    /// Capture before requesting permission or response content.
    #[wasm_bindgen(js_name = currentAuthority)]
    pub fn current_authority(&self, identity: String) -> js_sys::Promise {
        let state = self.state.clone();
        future_to_promise(async move {
            let mut state = state.lock().await;
            let resumed =
                soup_filter_cache_adapter::permissions::resume_crm_retirement(state.engine_mut()?)
                    .await;
            state.engine_result(resumed)?;
            let result = state.engine_mut()?.current_authority(&identity).await;
            to_js(&state.engine_result(result)?)
        })
    }

    /// Compare a fresh proof and retire its old snapshots while the owner is locked.
    #[wasm_bindgen(js_name = transitionAuthority)]
    pub fn transition_authority(
        &self,
        identity: String,
        expected: String,
        policy: String,
        visibility_revision: Option<f64>,
    ) -> js_sys::Promise {
        let state = self.state.clone();
        let ops = self.ops.clone();
        future_to_promise(async move {
            let expected = expected.parse::<uuid::Uuid>().map_err(err_js)?;
            let visibility_revision = match visibility_revision {
                None => None,
                Some(rev)
                    if rev.is_finite()
                        && rev >= 0.0
                        && rev.fract() == 0.0
                        && rev <= ((1u64 << 53) - 1) as f64 =>
                {
                    Some(rev as u64)
                }
                Some(_) => {
                    return Err(JsValue::from_str(
                        "invalid cache authority visibilityRevision",
                    ));
                }
            };
            let mut state = state.lock().await;
            state.forget_prepared_projections();
            let result =
                soup_filter_cache_adapter::permissions::transition_crm_authority_with_revision(
                    state.engine_mut()?,
                    &identity,
                    expected,
                    policy,
                    visibility_revision,
                )
                .await;
            let result = state.engine_result(result)?;
            to_js(&AuthorityTransitionWire {
                authority: result.authority,
                revision: result.revision.to_string(),
                affected_ops: ops.borrow().names(result.affected_ops),
                changed: result.changed,
            })
        })
    }
}
