----------------------------- MODULE ToastLifecycle -----------------------------
(*****************************************************************************
 * Abstract liveness check for the toast / shortcut-rebind lifecycle.
 *
 * Why a separate module: temporal checking of the full SkillManagerUI
 * model under a VIEW fails in TLC because the fairness formulas range
 * over Vars, including the step counter hidden by the view (observed
 * 2026-12-20, TLC 2.19 exception at Vars evaluation). This module
 * abstracts exactly the actions the liveness claims are about, with
 * guards copied from SkillManagerUI:
 *   - CloseOverlay is enabled whenever a toast is showing
 *     (toast pill click; code also auto-dismisses after 3s timeout);
 *   - RebindCapture / RebindCancel are always enabled while armed
 *     (a valid key captures, Esc cancels; code: settings.rs capture);
 *   - opening a toast requires no toast currently showing.
 * The full model is safety-checked (bounded) in MCInvariants/MCBound*;
 * this module proves the liveness pattern unboundedly for the abstract
 * lifecycle. It does not by itself prove the full model live.
 *****************************************************************************)
EXTENDS Naturals

VARIABLES overlay, armed
Vars == <<overlay, armed>>

Init == overlay = "None" /\ armed = FALSE

OpenCopied ==
    /\ overlay = "None" /\ overlay' = "Copied"
    /\ UNCHANGED armed

ArmRebind ==
    /\ overlay = "None" /\ overlay' = "Rebind" /\ armed' = TRUE

CloseAny ==
    /\ overlay /= "None"
    /\ overlay' = "None" /\ armed' = FALSE

TimeoutCopied ==  \* code: AdwToast timeout 3s (app.rs show_toast)
    /\ overlay = "Copied" /\ overlay' = "None"
    /\ UNCHANGED armed

CaptureShortcut ==
    /\ armed /\ overlay = "Rebind"
    /\ overlay' = "ShortcutCaptured" /\ armed' = FALSE

CancelCapture ==
    /\ armed /\ overlay = "Rebind"
    /\ overlay' = "RebindCancelled" /\ armed' = FALSE

Next ==
    \/ OpenCopied \/ ArmRebind \/ CloseAny \/ TimeoutCopied
    \/ CaptureShortcut \/ CancelCapture

Spec == Init /\ [][Next]_Vars

FairSpec ==
    /\ Spec
    /\ WF_Vars(CloseAny)
    /\ WF_Vars(TimeoutCopied)
    /\ WF_Vars(CaptureShortcut)
    /\ WF_Vars(CancelCapture)

CopiedClears == [](overlay = "Copied" ~> <>(overlay /= "Copied"))
ArmedClears == [](armed ~> <>~armed)

=============================================================================
