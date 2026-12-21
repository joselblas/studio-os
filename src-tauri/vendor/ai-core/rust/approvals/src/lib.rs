//! AI Core OS — Approval Engine (Rust implementation)
//!
//! Approval requests, decisions, policy checks, persistence.

use ai_core_contracts::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use thiserror::Error;

pub const APPROVALS_SDK_VERSION: &str = "0.1.0";

// ─── Types ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalScope {
    #[serde(rename = "type")]
    pub scope_type: String, // "design_review" | "workflow_gate" | "external_action" | "file_write" | "browser_action"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finding_ref: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workflow_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreApprovalRequest {
    pub id: String,
    pub action: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub status: String, // "pending" | "granted" | "denied" | "expired"
    pub requested_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub responded_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<HashMap<String, serde_json::Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub risk_level: Option<RiskLevel>,
    pub scope: ApprovalScope,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_approve_eligible: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ApprovalDecisionType {
    Approved,
    Rejected,
    Modified,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreApprovalDecision {
    #[serde(rename = "approvalId")]
    pub approval_id: String,
    pub decision: ApprovalDecisionType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(rename = "modifiedText", skip_serializing_if = "Option::is_none")]
    pub modified_text: Option<String>,
    #[serde(rename = "decidedAt")]
    pub decided_at: String,
    #[serde(rename = "decidedBy")]
    pub decided_by: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CorePolicyResult {
    pub allowed: bool,
    #[serde(rename = "requiresApproval")]
    pub requires_approval: bool,
    #[serde(rename = "riskLevel")]
    pub risk_level: RiskLevel,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Error)]
pub enum ApprovalError {
    #[error("Approval request not found: {0}")]
    NotFound(String),
    #[error("Approval request already decided: {0}")]
    AlreadyDecided(String),
    #[error("Persistence error: {0}")]
    PersistenceError(String),
    #[error("Policy error: {0}")]
    PolicyError(String),
}

// ─── Persistence Trait ─────────────────────────────────────────────────────

pub trait CoreApprovalPersistence: Send + Sync {
    fn save_request(&self, project_id: &str, request: &CoreApprovalRequest) -> Result<(), ApprovalError>;
    fn save_decision(&self, project_id: &str, decision: &CoreApprovalDecision) -> Result<(), ApprovalError>;
    fn get_request(&self, project_id: &str, approval_id: &str) -> Result<Option<CoreApprovalRequest>, ApprovalError>;
    fn list_requests(
        &self,
        project_id: &str,
        filter: Option<ApprovalFilter>,
    ) -> Result<Vec<CoreApprovalRequest>, ApprovalError>;
    fn list_decisions(
        &self,
        project_id: &str,
        filter: Option<DecisionFilter>,
    ) -> Result<Vec<CoreApprovalDecision>, ApprovalError>;
}

#[derive(Debug, Clone, Default)]
pub struct ApprovalFilter {
    pub task_id: Option<String>,
    pub status: Option<String>,
    pub scope_type: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct DecisionFilter {
    pub task_id: Option<String>,
}

// ─── Policy Checker Trait ──────────────────────────────────────────────────

pub trait CorePolicyChecker: Send + Sync {
    fn check(&self, request: &CoreApprovalRequest) -> CorePolicyResult;
}

/// One rule of a [`RulePolicyChecker`]: what to answer for a given scope type.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyRule {
    #[serde(rename = "scopeType")]
    pub scope_type: String,
    pub allowed: bool,
    #[serde(rename = "requiresApproval")]
    pub requires_approval: bool,
    #[serde(rename = "riskLevel")]
    pub risk_level: RiskLevel,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Policy checker driven by data. The host supplies the rules, the decision runs in Rust.
/// A request whose scope type matches no rule falls back to `default_rule`.
pub struct RulePolicyChecker {
    rules: Vec<PolicyRule>,
    default_rule: PolicyRule,
}

impl RulePolicyChecker {
    pub fn new(rules: Vec<PolicyRule>, default_rule: PolicyRule) -> Self {
        Self { rules, default_rule }
    }
}

impl CorePolicyChecker for RulePolicyChecker {
    fn check(&self, request: &CoreApprovalRequest) -> CorePolicyResult {
        let rule = self
            .rules
            .iter()
            .find(|r| r.scope_type == request.scope.scope_type)
            .unwrap_or(&self.default_rule);
        CorePolicyResult {
            allowed: rule.allowed,
            requires_approval: rule.requires_approval,
            risk_level: rule.risk_level,
            reason: rule.reason.clone(),
        }
    }
}

// ─── Approval Engine ───────────────────────────────────────────────────────

type EventCallback = Arc<dyn Fn(ApprovalEngineEvent) + Send + Sync>;

#[derive(Debug, Clone)]
pub struct ApprovalEngineEvent {
    pub event_type: String, // "requested" | "decided"
    pub request: CoreApprovalRequest,
    pub decision: Option<CoreApprovalDecision>,
}

pub struct CoreApprovalEngine {
    requests: RwLock<HashMap<String, CoreApprovalRequest>>,
    decisions: RwLock<HashMap<String, CoreApprovalDecision>>,
    listeners: RwLock<Vec<EventCallback>>,
    policy_checker: RwLock<Option<Arc<dyn CorePolicyChecker>>>,
    persistences: RwLock<HashMap<String, Arc<dyn CoreApprovalPersistence>>>,
    id_counter: RwLock<u64>,
}

impl CoreApprovalEngine {
    pub fn new() -> Self {
        Self {
            requests: RwLock::new(HashMap::new()),
            decisions: RwLock::new(HashMap::new()),
            listeners: RwLock::new(Vec::new()),
            policy_checker: RwLock::new(None),
            persistences: RwLock::new(HashMap::new()),
            id_counter: RwLock::new(0),
        }
    }

    pub fn set_policy_checker(&self, checker: Arc<dyn CorePolicyChecker>) {
        *self.policy_checker.write().unwrap() = Some(checker);
    }

    pub fn register_persistence(&self, project_id: &str, persistence: Arc<dyn CoreApprovalPersistence>) {
        self.persistences
            .write()
            .unwrap()
            .insert(project_id.to_string(), persistence);
    }

    fn get_persistence(&self, project_id: &str) -> Option<Arc<dyn CoreApprovalPersistence>> {
        self.persistences.read().unwrap().get(project_id).cloned()
    }

    pub fn create_request(
        &self,
        project_id: &str,
        mut input: CoreApprovalRequest,
    ) -> Result<CoreApprovalRequest, ApprovalError> {
        let seq = {
            let mut counter = self.id_counter.write().unwrap();
            *counter += 1;
            *counter
        };
        input.id = format!("approval-{}-{}", chrono::Utc::now().timestamp_millis(), seq);
        input.status = "pending".to_string();
        input.requested_at = chrono::Utc::now().to_rfc3339();

        let persistence = self.get_persistence(project_id);

        // Policy check
        let checker = self.policy_checker.read().unwrap().clone();
        if let Some(checker) = checker {
            let policy = checker.check(&input);
            if policy.allowed && !policy.requires_approval {
                input.status = "granted".to_string();
                let decision = CoreApprovalDecision {
                    approval_id: input.id.clone(),
                    decision: ApprovalDecisionType::Approved,
                    note: None,
                    modified_text: None,
                    decided_at: chrono::Utc::now().to_rfc3339(),
                    decided_by: "policy".to_string(),
                };
                self.decisions.write().unwrap().insert(input.id.clone(), decision.clone());
                if let Some(p) = persistence {
                    let _ = p.save_request(project_id, &input);
                    let _ = p.save_decision(project_id, &decision);
                }
                self.emit(ApprovalEngineEvent {
                    event_type: "decided".to_string(),
                    request: input.clone(),
                    decision: Some(decision),
                });
                return Ok(input);
            }
        }

        self.requests.write().unwrap().insert(input.id.clone(), input.clone());
        if let Some(p) = persistence {
            let _ = p.save_request(project_id, &input);
        }
        self.emit(ApprovalEngineEvent {
            event_type: "requested".to_string(),
            request: input.clone(),
            decision: None,
        });
        Ok(input)
    }

    pub fn get_pending_requests(
        &self,
        project_id: &str,
        filter: Option<ApprovalFilter>,
    ) -> Result<Vec<CoreApprovalRequest>, ApprovalError> {
        let mut all: Vec<CoreApprovalRequest> = self
            .requests
            .read()
            .unwrap()
            .values()
            .filter(|r| r.status == "pending")
            .cloned()
            .collect();

        // Also from persistence
        if let Some(p) = self.get_persistence(project_id) {
            if let Ok(persisted) = p.list_requests(project_id, filter.clone()) {
                for r in persisted {
                    if r.status == "pending" && !all.iter().any(|x| x.id == r.id) {
                        all.push(r);
                    }
                }
            }
        }

        // Apply filters
        if let Some(f) = filter {
            all.retain(|r| {
                if let Some(ref tid) = f.task_id {
                    if r.task_id.as_ref() != Some(tid) {
                        return false;
                    }
                }
                if let Some(ref st) = f.scope_type {
                    if r.scope.scope_type != *st {
                        return false;
                    }
                }
                true
            });
        }

        Ok(all)
    }

    pub fn get_request(
        &self,
        project_id: &str,
        approval_id: &str,
    ) -> Result<Option<CoreApprovalRequest>, ApprovalError> {
        if let Some(req) = self.requests.read().unwrap().get(approval_id) {
            return Ok(Some(req.clone()));
        }
        if let Some(p) = self.get_persistence(project_id) {
            return p.get_request(project_id, approval_id);
        }
        Ok(None)
    }

    pub fn respond(
        &self,
        project_id: &str,
        decision: CoreApprovalDecision,
    ) -> Result<(), ApprovalError> {
        let persistence = self.get_persistence(project_id);

        // Get or load request
        let mut request = self.requests.read().unwrap().get(&decision.approval_id).cloned();
        if request.is_none() {
            if let Some(p) = &persistence {
                request = p.get_request(project_id, &decision.approval_id)?;
                if let Some(ref r) = request {
                    self.requests.write().unwrap().insert(r.id.clone(), r.clone());
                }
            }
        }

        let mut request = request.ok_or_else(|| ApprovalError::NotFound(decision.approval_id.clone()))?;

        if request.status != "pending" {
            return Err(ApprovalError::AlreadyDecided(decision.approval_id.clone()));
        }

        request.status = match decision.decision {
            ApprovalDecisionType::Approved => "granted",
            ApprovalDecisionType::Rejected => "denied",
            ApprovalDecisionType::Modified => "granted",
        }
        .to_string();
        request.responded_at = Some(decision.decided_at.clone());

        self.decisions
            .write()
            .unwrap()
            .insert(decision.approval_id.clone(), decision.clone());
        self.requests
            .write()
            .unwrap()
            .insert(request.id.clone(), request.clone());

        if let Some(p) = persistence {
            let _ = p.save_request(project_id, &request);
            let _ = p.save_decision(project_id, &decision);
        }

        self.emit(ApprovalEngineEvent {
            event_type: "decided".to_string(),
            request,
            decision: Some(decision),
        });

        Ok(())
    }

    pub fn get_decision(
        &self,
        project_id: &str,
        approval_id: &str,
    ) -> Result<Option<CoreApprovalDecision>, ApprovalError> {
        if let Some(d) = self.decisions.read().unwrap().get(approval_id) {
            return Ok(Some(d.clone()));
        }
        if let Some(p) = self.get_persistence(project_id) {
            let decisions = p.list_decisions(project_id, None)?;
            return Ok(decisions.into_iter().find(|d| d.approval_id == approval_id));
        }
        Ok(None)
    }

    pub fn get_history(
        &self,
        project_id: &str,
        filter: Option<DecisionFilter>,
    ) -> Result<Vec<(CoreApprovalRequest, CoreApprovalDecision)>, ApprovalError> {
        let mut history = Vec::new();
        let decisions = self.decisions.read().unwrap();
        let requests = self.requests.read().unwrap();

        for (id, decision) in decisions.iter() {
            if let Some(request) = requests.get(id) {
                if let Some(ref f) = filter {
                    if let Some(ref tid) = f.task_id {
                        if request.task_id.as_ref() != Some(tid) {
                            continue;
                        }
                    }
                }
                history.push((request.clone(), decision.clone()));
            }
        }

        Ok(history)
    }

    pub fn check_policy(&self, request: &CoreApprovalRequest) -> CorePolicyResult {
        let checker = self.policy_checker.read().unwrap().clone();
        if let Some(checker) = checker {
            checker.check(request)
        } else {
            CorePolicyResult {
                allowed: false,
                requires_approval: true,
                risk_level: request.risk_level.unwrap_or(RiskLevel::Medium),
                reason: Some("No policy checker configured".to_string()),
            }
        }
    }

    pub fn on_event(&self, callback: EventCallback) {
        self.listeners.write().unwrap().push(callback);
    }

    fn emit(&self, event: ApprovalEngineEvent) {
        let listeners: Vec<EventCallback> = self.listeners.read().unwrap().clone();
        for listener in listeners {
            listener(event.clone());
        }
    }
}

impl Default for CoreApprovalEngine {
    fn default() -> Self {
        Self::new()
    }
}

// ─── Factory Functions ─────────────────────────────────────────────────────

pub fn create_workflow_gate_request(
    workflow_id: &str,
    step_id: &str,
    step_name: &str,
    task_id: &str,
    agent_id: Option<&str>,
) -> CoreApprovalRequest {
    CoreApprovalRequest {
        id: String::new(),
        action: format!("workflow_review:{}:{}", workflow_id, step_id),
        description: Some(format!("Review step \"{}\" in workflow {}", step_name, workflow_id)),
        status: "pending".to_string(),
        requested_at: String::new(),
        responded_at: None,
        task_id: Some(task_id.to_string()),
        agent_id: agent_id.map(|s| s.to_string()),
        context: Some(HashMap::from([
            ("workflowId".to_string(), serde_json::json!(workflow_id)),
            ("stepId".to_string(), serde_json::json!(step_id)),
            ("stepName".to_string(), serde_json::json!(step_name)),
            ("gateType".to_string(), serde_json::json!("workflow_review")),
        ])),
        risk_level: Some(RiskLevel::Low),
        scope: ApprovalScope {
            scope_type: "workflow_gate".to_string(),
            finding_ref: None,
            step_id: Some(step_id.to_string()),
            workflow_id: Some(workflow_id.to_string()),
            action: None,
            target: None,
        },
        auto_approve_eligible: Some(false),
    }
}

pub fn create_design_review_request(
    finding_ref: &str,
    task_id: &str,
    agent_id: Option<&str>,
) -> CoreApprovalRequest {
    CoreApprovalRequest {
        id: String::new(),
        action: format!("design_review:{}", finding_ref),
        description: Some("Review design analysis output".to_string()),
        status: "pending".to_string(),
        requested_at: String::new(),
        responded_at: None,
        task_id: Some(task_id.to_string()),
        agent_id: agent_id.map(|s| s.to_string()),
        context: None,
        risk_level: Some(RiskLevel::Low),
        scope: ApprovalScope {
            scope_type: "design_review".to_string(),
            finding_ref: Some(finding_ref.to_string()),
            step_id: None,
            workflow_id: None,
            action: None,
            target: None,
        },
        auto_approve_eligible: Some(false),
    }
}

pub fn create_external_action_request(
    action: &str,
    target: &str,
    task_id: &str,
    agent_id: Option<&str>,
) -> CoreApprovalRequest {
    CoreApprovalRequest {
        id: String::new(),
        action: action.to_string(),
        description: Some(format!("External action: {} → {}", action, target)),
        status: "pending".to_string(),
        requested_at: String::new(),
        responded_at: None,
        task_id: Some(task_id.to_string()),
        agent_id: agent_id.map(|s| s.to_string()),
        context: Some(HashMap::from([
            ("action".to_string(), serde_json::json!(action)),
            ("target".to_string(), serde_json::json!(target)),
            ("gateType".to_string(), serde_json::json!("external_action")),
        ])),
        risk_level: Some(RiskLevel::High),
        scope: ApprovalScope {
            scope_type: "external_action".to_string(),
            finding_ref: None,
            step_id: None,
            workflow_id: None,
            action: Some(action.to_string()),
            target: Some(target.to_string()),
        },
        auto_approve_eligible: Some(false),
    }
}

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_create_workflow_gate_request() {
        let req = create_workflow_gate_request("wf-1", "step-1", "Design Review", "run-1", None);
        assert_eq!(req.action, "workflow_review:wf-1:step-1");
        assert_eq!(req.scope.scope_type, "workflow_gate");
        assert_eq!(req.scope.step_id, Some("step-1".to_string()));
    }

    #[test]
    fn test_create_design_review_request() {
        let req = create_design_review_request("finding-1", "activity-1", Some("agent-1"));
        assert_eq!(req.action, "design_review:finding-1");
        assert_eq!(req.scope.scope_type, "design_review");
        assert_eq!(req.agent_id, Some("agent-1".to_string()));
    }

    #[test]
    fn test_create_external_action_request() {
        let req = create_external_action_request("send_email", "user@example.com", "task-1", None);
        assert_eq!(req.action, "send_email");
        assert_eq!(req.scope.scope_type, "external_action");
        assert_eq!(req.risk_level, Some(RiskLevel::High));
    }

    #[test]
    fn test_engine_create_and_get_request() {
        let engine = CoreApprovalEngine::new();
        let req = create_workflow_gate_request("wf-1", "step-1", "Test", "run-1", None);
        let created = engine.create_request("project-1", req).unwrap();
        assert_eq!(created.status, "pending");
        assert!(!created.id.is_empty());

        let fetched = engine.get_request("project-1", &created.id).unwrap();
        assert!(fetched.is_some());
        assert_eq!(fetched.unwrap().id, created.id);
    }

    #[test]
    fn test_engine_respond() {
        let engine = CoreApprovalEngine::new();
        let req = create_workflow_gate_request("wf-1", "step-1", "Test", "run-1", None);
        let created = engine.create_request("project-1", req).unwrap();

        let decision = CoreApprovalDecision {
            approval_id: created.id.clone(),
            decision: ApprovalDecisionType::Approved,
            note: Some("Looks good".to_string()),
            modified_text: None,
            decided_at: chrono::Utc::now().to_rfc3339(),
            decided_by: "designer".to_string(),
        };

        engine.respond("project-1", decision).unwrap();

        let updated = engine.get_request("project-1", &created.id).unwrap().unwrap();
        assert_eq!(updated.status, "granted");
    }

    #[test]
    fn test_engine_get_pending() {
        let engine = CoreApprovalEngine::new();
        let req1 = create_workflow_gate_request("wf-1", "step-1", "Test", "run-1", None);
        let req2 = create_design_review_request("finding-1", "activity-1", None);
        engine.create_request("project-1", req1).unwrap();
        engine.create_request("project-1", req2).unwrap();

        let pending = engine.get_pending_requests("project-1", None).unwrap();
        assert_eq!(pending.len(), 2);
    }

    fn rule(scope: &str, allowed: bool, requires: bool, risk: RiskLevel) -> PolicyRule {
        PolicyRule {
            scope_type: scope.to_string(),
            allowed,
            requires_approval: requires,
            risk_level: risk,
            reason: Some(format!("rule for {}", scope)),
        }
    }

    #[test]
    fn test_rule_policy_checker_matches_scope_and_falls_back() {
        let checker = RulePolicyChecker::new(
            vec![rule("external_action", false, true, RiskLevel::High)],
            rule("default", false, true, RiskLevel::Medium),
        );
        let external = create_external_action_request("publish", "site", "t1", None);
        let r = checker.check(&external);
        assert_eq!(r.risk_level, RiskLevel::High);
        assert!(r.requires_approval);

        let design = create_design_review_request("f", "t1", None);
        assert_eq!(checker.check(&design).risk_level, RiskLevel::Medium);
    }

    #[test]
    fn test_policy_can_auto_grant_and_emits_decided() {
        let engine = CoreApprovalEngine::new();
        engine.set_policy_checker(Arc::new(RulePolicyChecker::new(
            vec![rule("design_review", true, false, RiskLevel::Low)],
            rule("default", false, true, RiskLevel::Medium),
        )));
        let seen = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let sink = seen.clone();
        engine.on_event(Arc::new(move |e| sink.lock().unwrap().push(e.event_type)));

        let created = engine
            .create_request("p", create_design_review_request("f", "t1", None))
            .unwrap();
        assert_eq!(created.status, "granted");
        assert_eq!(seen.lock().unwrap().as_slice(), ["decided"]);
    }
}
