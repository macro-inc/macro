use super::*;
use crate::models::ListScope;
use ai_billing_core::{AiAdmissionError, DenyReason};

#[tokio::test]
async fn manual_admission_keeps_error_type_and_uses_stored_owner_without_gating_management() {
    for error in [
        AiAdmissionError::Denied(DenyReason::AllowanceExhausted),
        AiAdmissionError::Unavailable,
    ] {
        let service = service(true);
        set_admission_error(&service, error);
        let action = service
            .create_action(&user_principal(), configuration(false))
            .await
            .unwrap();
        let id = action.id.unwrap();
        let stored_owner = user();
        let returned = service
            .execute_action_now(owner_receipt(id), None)
            .await
            .unwrap_err();
        assert_eq!(returned.downcast_ref::<AiAdmissionError>(), Some(&error));
        assert_eq!(
            service.executor.calls.lock().unwrap()[0]
                .owner_user()
                .unwrap(),
            &stored_owner
        );
        assert_eq!(
            service
                .get_actions(user(), true, ListScope::TopLevel)
                .await
                .unwrap()
                .len(),
            1
        );
        service
            .update_action(
                edit_receipt(id),
                update(configuration(false)),
                Requester::Person,
            )
            .await
            .unwrap();
        service
            .set_enabled(edit_receipt(id), false, Requester::Person)
            .await
            .unwrap();
        service
            .get_execution_records(view_receipt(id))
            .await
            .unwrap();
        service.delete_action(owner_receipt(id)).await.unwrap();
        assert!(
            service
                .get_actions(user(), true, ListScope::TopLevel)
                .await
                .unwrap()
                .is_empty()
        );
        assert_eq!(service.executor.calls.lock().unwrap().len(), 1);
    }
}
