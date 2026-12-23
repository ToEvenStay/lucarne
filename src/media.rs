//! Lecteurs de musique : titre en cours et commandes, par événements Apple.
//!
//! macOS demande à l'utilisateur d'accepter, une fois par lecteur. On ne provoque
//! cette question que sur un clic, jamais au simple survol.

use objc2::rc::Retained;
use objc2_app_kit::NSRunningApplication;
use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventSendOptions};

/// Lecteurs pilotables, avec la famille de leurs commandes. Ils partagent le reste du vocabulaire.
const PLAYERS: [(&str, u32); 2] = [("com.spotify.client", code(b"spfy")), ("com.apple.Music", code(b"hook"))];

/// Codes de <AERegistry.h>, <AEDataModel.h> et des dictionnaires de Spotify et de Musique.
const CORE: u32 = code(b"core");
const GET: u32 = code(b"getd");
const DIRECT: u32 = code(b"----");
const ERROR: u32 = code(b"errn");
const PROPERTY: u32 = code(b"prop");
const PLAYER_STATE: u32 = code(b"pPlS");
const PLAYING: u32 = code(b"kPSP");
const CURRENT_TRACK: u32 = code(b"pTrk");
const NAME: u32 = code(b"pnam");
const ARTIST: u32 = code(b"pArt");

const ANY_RETURN_ID: i16 = -1;
const NO_PROMPT: usize = 0x0002_0000;
const REFUSED: isize = -1743;
const NOT_ASKED_YET: isize = -1744;

/// Un lecteur occupé ne doit pas trop retarder l'affichage (d'ordinaire, il répond en 40 ms) ;
/// une commande peut attendre la réponse de l'utilisateur.
const READ_TIMEOUT: f64 = 1.0;
const COMMAND_TIMEOUT: f64 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Previous,
    Toggle,
    Next,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Player {
    pid: i32,
    family: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// Titre vide : rien n'est chargé dans le lecteur.
    Ready {
        playing: bool,
        title: String,
        artist: String,
    },
    NotAskedYet,
    Refused,
}

const fn code(name: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*name)
}

impl Player {
    /// Le lecteur qui se trouve parmi ces processus, s'il y en a un.
    pub fn among(pids: &[i32]) -> Option<Self> {
        pids.iter().find_map(|&pid| {
            let app = NSRunningApplication::runningApplicationWithProcessIdentifier(pid)?;
            let id = app.bundleIdentifier()?.to_string();
            let (_, family) = PLAYERS.iter().find(|(known, _)| *known == id)?;
            Some(Self { pid, family: *family })
        })
    }

    /// `None` si le lecteur ne répond pas.
    pub fn status(&self) -> Option<Status> {
        let state = match self.read(&property(PLAYER_STATE, None)) {
            Ok(state) => state,
            Err(NOT_ASKED_YET) => return Some(Status::NotAskedYet),
            Err(REFUSED) => return Some(Status::Refused),
            Err(_) => return None,
        };
        let track = property(CURRENT_TRACK, None);
        let text = |name| {
            let value = self.read(&property(name, Some(&track))).ok();
            value.and_then(|v| v.stringValue()).map(|s| s.to_string()).unwrap_or_default()
        };
        Some(Status::Ready {
            playing: state.enumCodeValue() == PLAYING,
            title: text(NAME),
            artist: text(ARTIST),
        })
    }

    /// Peut afficher la question de macOS, et attend alors la réponse : jamais sur le thread principal.
    pub fn send(&self, command: Command) {
        let id = match command {
            Command::Previous => code(b"Prev"),
            Command::Toggle => code(b"PlPs"),
            Command::Next => code(b"Next"),
        };
        let event = self.event(self.family, id);
        let _ =
            event.sendEventWithOptions_timeout_error(NSAppleEventSendOptions::WaitForReply, COMMAND_TIMEOUT);
    }

    /// Fait poser la question de macOS sans toucher à la lecture. Attend la réponse, comme `send`.
    pub fn ask(&self) {
        let _ =
            self.get(&property(PLAYER_STATE, None), NSAppleEventSendOptions::WaitForReply, COMMAND_TIMEOUT);
    }

    fn read(&self, what: &NSAppleEventDescriptor) -> Result<Retained<NSAppleEventDescriptor>, isize> {
        let options = NSAppleEventSendOptions(NSAppleEventSendOptions::WaitForReply.0 | NO_PROMPT);
        self.get(what, options, READ_TIMEOUT)
    }

    fn get(
        &self,
        what: &NSAppleEventDescriptor,
        options: NSAppleEventSendOptions,
        timeout: f64,
    ) -> Result<Retained<NSAppleEventDescriptor>, isize> {
        let event = self.event(CORE, GET);
        event.setParamDescriptor_forKeyword(what, DIRECT);
        let reply = event.sendEventWithOptions_timeout_error(options, timeout).map_err(|e| e.code())?;
        answer(&reply)
    }

    /// Adressé au processus, et non à l'app : une commande ne relance jamais un lecteur fermé.
    fn event(&self, class: u32, id: u32) -> Retained<NSAppleEventDescriptor> {
        let target = NSAppleEventDescriptor::descriptorWithProcessIdentifier(self.pid);
        NSAppleEventDescriptor::appleEventWithEventClass_eventID_targetDescriptor_returnID_transactionID(
            class,
            id,
            Some(&target),
            ANY_RETURN_ID,
            0,
        )
    }
}

/// Un refus, de macOS ou du lecteur, arrive dans la réponse elle-même et non comme un échec d'envoi.
fn answer(reply: &NSAppleEventDescriptor) -> Result<Retained<NSAppleEventDescriptor>, isize> {
    match reply.paramDescriptorForKeyword(ERROR).map_or(0, |e| e.int32Value()) {
        0 => reply.paramDescriptorForKeyword(DIRECT).ok_or(0),
        error => Err(error as isize),
    }
}

/// « Telle propriété de tel objet », ou de l'app elle-même.
fn property(name: u32, of: Option<&NSAppleEventDescriptor>) -> Retained<NSAppleEventDescriptor> {
    let app = NSAppleEventDescriptor::nullDescriptor();
    let record = NSAppleEventDescriptor::recordDescriptor();
    record.setDescriptor_forKeyword(&NSAppleEventDescriptor::descriptorWithTypeCode(PROPERTY), code(b"want"));
    record.setDescriptor_forKeyword(&NSAppleEventDescriptor::descriptorWithEnumCode(PROPERTY), code(b"form"));
    record.setDescriptor_forKeyword(&NSAppleEventDescriptor::descriptorWithTypeCode(name), code(b"seld"));
    record.setDescriptor_forKeyword(of.unwrap_or(&app), code(b"from"));
    record.coerceToDescriptorType(code(b"obj ")).unwrap_or(record)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn designe_le_titre_du_morceau_en_cours() {
        let title = property(NAME, Some(&property(CURRENT_TRACK, None)));
        assert_eq!(title.descriptorType(), code(b"obj "));
        let track = title.descriptorForKeyword(code(b"from")).expect("contient le morceau");
        assert_eq!(track.descriptorType(), code(b"obj "));
        let wanted = track.descriptorForKeyword(code(b"seld")).expect("contient la propriété");
        assert_eq!(wanted.typeCodeValue(), CURRENT_TRACK);
    }

    #[test]
    fn lit_le_refus_dans_la_reponse() {
        let player = Player { pid: std::process::id() as i32, family: CORE };
        let reply = player.event(code(b"aevt"), code(b"ansr"));
        let number = |n| NSAppleEventDescriptor::descriptorWithInt32(n);
        reply.setParamDescriptor_forKeyword(&number(NOT_ASKED_YET as i32), ERROR);
        assert_eq!(answer(&reply).err(), Some(NOT_ASKED_YET));
        reply.setParamDescriptor_forKeyword(&number(0), ERROR);
        reply.setParamDescriptor_forKeyword(&number(7), DIRECT);
        assert_eq!(answer(&reply).map(|v| v.int32Value()), Ok(7));
    }

    #[test]
    fn ignore_les_autres_apps() {
        assert!(Player::among(&[std::process::id() as i32, -1]).is_none());
    }
}
