//! Camera tracks attached to specific callbacks in the installed campaign.
//! Node numbers are local to an event. Branches with the same node number do
//! not necessarily share a shot.
use super::*;

/// A camera track can show several speakers, so a change of voice alone is
/// not a reason to interrupt the pan. HILL_Main keeps the same camera for the
/// whole conversation.
pub(super) fn holds(cue: Cue) -> bool {
    matches!(cue, Cue::Petrin)
}

/// Groups used by the location scripts before starting a conversation.
/// The other settings are staged in their chapter-specific handlers.
pub(super) fn mark(cue: Cue) -> Option<i32> {
    use Cue::*;
    Some(match cue {
        Fealty | Pledge | Ahzra | Petrin | Vaclav | Brandl | BrandlAgain | ReturnArm
        | PrinceReturn | Mendel | EnterParty | OrvusFirst | OrvusAmulet | ReturnJournal
        | MeetLuther | Mugger | NotDead | MeetDev | DevReturn | GetCodes | Hank | MeetEmelia
        | MeetEmeliaNoPink | SecondEmelia | EmeliaGoodbye => 0,
        Knights | JosefSecond | Request | Exchange | RequestReturn | Spill | Exposure => 1,
        MercuryFight => 5,
        _ => return None,
    })
}

pub(super) fn track(cue: Cue, event: usize, node: usize) -> Option<(&'static str, f32)> {
    use Cue::*;
    let path = match (cue, event, node) {
        (Knights, 0, 0) => "Knights.ncp",
        (Ahzra, 0, 0 | 2) => "AhzraLair.ncp",
        (Siege, 0, 0 | 4) => "CNVTAttack.ncp",
        (Awaken, 0, 17) => "CrossToss.ncp",
        (Fealty, 0..=2, 0) | (Fealty, 3, 1) | (Pledge, 0, 0) => "Fealty.ncp",
        (Fealty, 4, 0) | (Pledge, 0, 7) => "UnivBalcony.ncp",
        (Petrin, 0, 0) => return Some(("HILLBehold.ncp", 45.)),
        (MercuryFight, 0, 0) => "MON1Fight.ncp",
        (Mendel, 0, 0) => "RunPed.ncp",
        (JosefSecond, 0, 4 | 8)
        | (Request, 0, 1)
        | (Exchange, 0, 0)
        | (RequestReturn, 0, 3 | 7 | 12) => "JosefDrinksVitae.ncp",
        (Brandl, 0, 0 | 2 | 6)
        | (Brandl, 1, 0 | 2)
        | (BrandlAgain | PrinceReturn, 0, 0)
        | (ReturnArm, 0, 1 | 5)
        | (ReturnArm, 1, 0) => "BrandlChair.ncp",
        (Vaclav, 0, 0 | 2) => "VaclavPOV.ncp",
        (OrvusFirst, 0, 0 | 3) | (OrvusAmulet, 0, 12) | (ReturnJournal, 0, 1) => {
            "OrderOfHermes.ncp"
        }
        (EnterParty, 0, 0) => "WesternRingStrasse.ncp",
        (MeetLuther, 0, 0) => "GlorifyCainWindow.ncp",
        (MeetLuther, 0, 2 | 9 | 17 | 21 | 23) => "OverLutherAtParty.ncp",
        (MeetLuther, 0, 6 | 14) | (MeetLuther, 1, 0) | (LutherReturn, 0, 0) => "LutherPOV.ncp",
        (WarRoom, 0, 1) => "TEU2MapRoom.ncp",
        (SerenaCorpse, 0, 5) => "SerenaCast.ncp",
        (Arcanulum, 0, 0) => return Some(("HHX1Arcanulum.ncp", 75.)),
        (EtriusFirst, 0, 0) => "HexEtriusAppear.ncp",
        (MountainMob, 0, 0) => "VYSM_Mob.ncp",
        (CastleFall, 0, 0) => "VysAnezkaLookAtChris.ncp",
        (CastleFall, 0, 1) => "VysChrisLookAtAnezka.ncp",
        (CastleFall, 0, 10) => return Some(("VysRotateCam.ncp", 35.)),
        (CastleFall, 0, 15) => return Some(("VysWallsFall.ncp", 20.)),
        (CastleFall, 0, 16) => "VysChrisAndAnezka.ncp",
        (CastleFall, 0, 18) => "VysWallsFall.ncp",
        (Spill | Exposure, 0, 0) => "LeoVitae.ncp",
        (Mugger, 0, 5) => "Mugger.ncp",
        (PinkModern, 0, 0) => "PinkModern.ncp",
        (NotDead, 0, 0) => "SET4LucretiaVipers.ncp",
        (Stowaways, 0, 0) => return Some(("cargStowaway.ncp", 75.)),
        (InterpolDie, 0, 1) => "CARGInterpolDie.ncp",
        (LilyIdent, 0, 0) => "CARGLilyIdent.ncp",
        (Nightmare, 0, 0) => "CARGLilyHoldChris.ncp",
        (SabbatAttack, 0, 0) => "SaveSamuelCloseUp.ncp",
        (SabbatAttack, 0, 1) => "SaveSamuelOTS.ncp",
        (MeetDev, 0, 0) => "DevNullOverhead.ncp",
        (MeetDev, 0, 4 | 10 | 27 | 37) | (GetCodes, 0, 14) | (DevReturn, 0, 0) => "DevNullSide.ncp",
        (MeetDev, 0, 6 | 12 | 17 | 23 | 32 | 40)
        | (GetCodes, 0, 0 | 4 | 7 | 11 | 16 | 19 | 22)
        | (DevAfter, 0, 0) => "DevNullPOV.ncp",
        (MeetDev, 0, 14 | 21 | 25 | 35) => "DevNullArray.ncp",
        (Hank, 0, 2) => "HankDoors.ncp",
        (EnterSewers, 0, 0 | 2 | 4) => "EnterSewers.ncp",
        (Chamber, 0, 3 | 9) | (Chamber, 1 | 2, 0) => "Underprince.ncp",
        (AttachTrans, 0, 0 | 2) => "Transponder.ncp",
        (BigAl, 0, 0 | 3 | 7 | 10) | (AlSneak | AlSquat, 0, 0) | (AfterAlAttack, 0, 1) => {
            "WAR3AlPartyAngB.ncp"
        }
        (BigAl, 0, 2 | 9) => "WAR3AlPOV.ncp",
        (AfterAlAttack, 0, 0) => "PinkAttack.ncp",
        (MeetEmelia, 0, 0 | 2 | 5)
        | (MeetEmeliaNoPink, 0, 0 | 2)
        | (EmeliaGoodbye | SecondEmelia, 0, 0) => "NewMoonRegister.ncp",
        (SistersNY, 1, 0) => "ChokeKazi.ncp",
        (OrsiToss, 0, 0 | 1) => "OrsiToss.ncp",
        (BrokenLibussa, 0, 0) => "LibussaCrazed.ncp",
        (OfferVuk, 0, 0 | 8) | (FleshDrop, 0, 0) => "MeetVuk.ncp",
        (OfferVuk, 0, 4 | 15 | 23) | (FleshDrop, 0, 1 | 2) => "MeetVukOverhead.ncp",
        _ => return None,
    };
    Some((path, 30.))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alternate_branches_do_not_borrow_the_first_event_camera() {
        assert_eq!(track(Cue::Fealty, 0, 0), Some(("Fealty.ncp", 30.)));
        assert_eq!(track(Cue::Fealty, 4, 0), Some(("UnivBalcony.ncp", 30.)));
        assert!(track(Cue::Fealty, 3, 0).is_none());
        assert_eq!(track(Cue::SistersNY, 1, 0), Some(("ChokeKazi.ncp", 30.)));
        assert!(track(Cue::SistersNY, 2, 0).is_none());
        assert_eq!(track(Cue::Awaken, 0, 17), Some(("CrossToss.ncp", 30.)));
        assert!(track(Cue::Awaken, 0, 16).is_none());
    }
}
