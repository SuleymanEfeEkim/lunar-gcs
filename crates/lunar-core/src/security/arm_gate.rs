//! Arm permission rules and pre-arm security gates (ROADMAP 8.3).
//!
//! Evaluates whether the security posture allows arming the vehicle.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArmContext {
    /// Our link enforces signing.
    pub link_signing: bool,
    /// Last vehicle HEARTBEAT signature == Verified.
    pub vehicle_heartbeat_verified: bool,
    /// Any MAVLink 1 packet seen from the vehicle sysid.
    pub mavlink1_seen: bool,
    /// ForeignGcs or ForeignCommand seen in the last 30 s.
    pub foreign_gcs_recent: bool,
    /// Link is currently degraded.
    pub link_degraded: bool,
    /// Full parameter list has been pulled from the vehicle.
    pub params_loaded: bool,
    /// Any critical failsafe setting is disabled/misconfigured.
    pub failsafe_danger: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArmBlocker {
    UnsignedLink,
    VehicleNotSigning,
    Mavlink1Link,
    ForeignGcsActive,
    LinkDegraded,
    ParamsNotLoaded,
    FailsafeMisconfigured,
}

/// Check security arm blockers in strict priority order.
/// An empty return vector indicates arming is allowed.
pub fn arm_blockers(ctx: &ArmContext) -> Vec<ArmBlocker> {
    let mut blockers = Vec::new();
    if !ctx.link_signing {
        blockers.push(ArmBlocker::UnsignedLink);
    }
    if !ctx.vehicle_heartbeat_verified {
        blockers.push(ArmBlocker::VehicleNotSigning);
    }
    if ctx.mavlink1_seen {
        blockers.push(ArmBlocker::Mavlink1Link);
    }
    if ctx.foreign_gcs_recent {
        blockers.push(ArmBlocker::ForeignGcsActive);
    }
    if ctx.link_degraded {
        blockers.push(ArmBlocker::LinkDegraded);
    }
    if !ctx.params_loaded {
        blockers.push(ArmBlocker::ParamsNotLoaded);
    }
    if ctx.failsafe_danger {
        blockers.push(ArmBlocker::FailsafeMisconfigured);
    }
    blockers
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clear_context() -> ArmContext {
        ArmContext {
            link_signing: true,
            vehicle_heartbeat_verified: true,
            mavlink1_seen: false,
            foreign_gcs_recent: false,
            link_degraded: false,
            params_loaded: true,
            failsafe_danger: false,
        }
    }

    #[test]
    fn all_clear_allows_arming() {
        let ctx = clear_context();
        assert_eq!(arm_blockers(&ctx), Vec::<ArmBlocker>::new());
    }

    #[test]
    fn unsigned_link_blocks_arm() {
        let mut ctx = clear_context();
        ctx.link_signing = false;
        assert_eq!(arm_blockers(&ctx), vec![ArmBlocker::UnsignedLink]);
    }

    #[test]
    fn vehicle_not_signing_blocks_arm() {
        let mut ctx = clear_context();
        ctx.vehicle_heartbeat_verified = false;
        assert_eq!(arm_blockers(&ctx), vec![ArmBlocker::VehicleNotSigning]);
    }

    #[test]
    fn mavlink1_seen_blocks_arm() {
        let mut ctx = clear_context();
        ctx.mavlink1_seen = true;
        assert_eq!(arm_blockers(&ctx), vec![ArmBlocker::Mavlink1Link]);
    }

    #[test]
    fn foreign_gcs_recent_blocks_arm() {
        let mut ctx = clear_context();
        ctx.foreign_gcs_recent = true;
        assert_eq!(arm_blockers(&ctx), vec![ArmBlocker::ForeignGcsActive]);
    }

    #[test]
    fn link_degraded_blocks_arm() {
        let mut ctx = clear_context();
        ctx.link_degraded = true;
        assert_eq!(arm_blockers(&ctx), vec![ArmBlocker::LinkDegraded]);
    }

    #[test]
    fn params_not_loaded_blocks_arm() {
        let mut ctx = clear_context();
        ctx.params_loaded = false;
        assert_eq!(arm_blockers(&ctx), vec![ArmBlocker::ParamsNotLoaded]);
    }

    #[test]
    fn failsafe_danger_blocks_arm() {
        let mut ctx = clear_context();
        ctx.failsafe_danger = true;
        assert_eq!(arm_blockers(&ctx), vec![ArmBlocker::FailsafeMisconfigured]);
    }

    #[test]
    fn multiple_blockers_in_exact_order() {
        let ctx = ArmContext {
            link_signing: false,
            vehicle_heartbeat_verified: false,
            mavlink1_seen: true,
            foreign_gcs_recent: true,
            link_degraded: true,
            params_loaded: false,
            failsafe_danger: true,
        };
        assert_eq!(
            arm_blockers(&ctx),
            vec![
                ArmBlocker::UnsignedLink,
                ArmBlocker::VehicleNotSigning,
                ArmBlocker::Mavlink1Link,
                ArmBlocker::ForeignGcsActive,
                ArmBlocker::LinkDegraded,
                ArmBlocker::ParamsNotLoaded,
                ArmBlocker::FailsafeMisconfigured,
            ]
        );
    }
}
