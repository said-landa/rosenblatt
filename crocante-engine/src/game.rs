use std::{
    f32::consts::TAU,
    fs::{self, File},
    io::{self, Write},
    path::Path,
};

pub const STONE: [f32; 3] = [-1.45, 0.0, 2.6];
pub const WOOD: [f32; 3] = [1.55, 0.0, 0.65];
pub const WORKBENCH: [f32; 3] = [0.0, 0.0, -2.5];

const EYE_HEIGHT: f32 = 1.55;
const WALK_SPEED: f32 = 3.1;
const WALK_LIMIT: f32 = 8.7;
const GATHER_REACH: f32 = 1.4;
const ASSEMBLY_REACH: f32 = 2.0;
const BENCH_RADIUS: f32 = 0.93;
const SAVE_HEADER: &[u8] = b"RBP1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    GatherStone,
    GatherWood,
    AssembleAxe,
}

impl Action {
    pub fn label(self) -> &'static str {
        match self {
            Self::GatherStone => "GATHER STONE",
            Self::GatherWood => "GATHER WOOD",
            Self::AssembleAxe => "ASSEMBLE AXE",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub gathered_stone: bool,
    pub gathered_wood: bool,
    pub assembled_axe: bool,
}

impl Progress {
    pub fn load(path: &Path) -> io::Result<Self> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error),
        };
        let Some([flags @ (0..=3 | 7)]) = bytes.strip_prefix(SAVE_HEADER) else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Invalid Rosenblatt save",
            ));
        };
        Ok(Self {
            gathered_stone: flags & 1 != 0,
            gathered_wood: flags & 2 != 0,
            assembled_axe: flags & 4 != 0,
        })
    }

    pub fn save(self, path: &Path) -> io::Result<()> {
        if let Some(directory) = path.parent() {
            fs::create_dir_all(directory)?;
        }
        let temporary_path = path.with_extension("tmp");
        let mut file = File::create(&temporary_path)?;
        let flags = self.gathered_stone as u8
            | (self.gathered_wood as u8) << 1
            | (self.assembled_axe as u8) << 2;
        file.write_all(SAVE_HEADER)?;
        file.write_all(&[flags])?;
        file.sync_all()?;
        fs::rename(temporary_path, path)
    }

    pub fn goal(self) -> &'static str {
        match (self.gathered_stone, self.gathered_wood, self.assembled_axe) {
            (_, _, true) => "STONE AXE COMPLETE",
            (true, true, false) => "REACH THE WORKBENCH",
            (true, false, false) => "FIND A STICK",
            (false, true, false) => "FIND A STONE",
            (false, false, false) => "FIND STONE AND WOOD",
        }
    }

    pub fn inventory(self) -> &'static str {
        match (self.gathered_stone, self.gathered_wood, self.assembled_axe) {
            (_, _, true) => "STONE AXE",
            (true, true, false) => "STONE 1/1  WOOD 1/1",
            (true, false, false) => "STONE 1/1  WOOD 0/1",
            (false, true, false) => "STONE 0/1  WOOD 1/1",
            (false, false, false) => "STONE 0/1  WOOD 0/1",
        }
    }
}

pub struct Game {
    pub eye: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub progress: Progress,
}

impl Game {
    pub fn new(progress: Progress) -> Self {
        Self {
            eye: [0.0, EYE_HEIGHT, 5.5],
            yaw: 0.0,
            pitch: -0.20,
            progress,
        }
    }

    pub fn walk(&mut self, [strafe, forward]: [f32; 2], seconds: f32) {
        let (sin, cos) = self.yaw.sin_cos();
        let distance = WALK_SPEED * seconds;
        let next_x = (self.eye[0] + (strafe * cos + forward * sin) * distance)
            .clamp(-WALK_LIMIT, WALK_LIMIT);
        let next_z = (self.eye[2] + (strafe * sin - forward * cos) * distance)
            .clamp(-WALK_LIMIT, WALK_LIMIT);

        let mut candidate = [next_x, self.eye[1], self.eye[2]];
        if !within_reach(candidate, WORKBENCH, BENCH_RADIUS) {
            self.eye[0] = next_x;
        }
        candidate = [self.eye[0], self.eye[1], next_z];
        if !within_reach(candidate, WORKBENCH, BENCH_RADIUS) {
            self.eye[2] = next_z;
        }
    }

    pub fn look(&mut self, horizontal: f32, vertical: f32) {
        self.yaw = (self.yaw + horizontal).rem_euclid(TAU);
        self.pitch = (self.pitch + vertical).clamp(-1.25, 1.25);
    }

    pub fn nearby_action(&self) -> Option<Action> {
        if !self.progress.gathered_stone && within_reach(self.eye, STONE, GATHER_REACH) {
            return Some(Action::GatherStone);
        }
        if !self.progress.gathered_wood && within_reach(self.eye, WOOD, GATHER_REACH) {
            return Some(Action::GatherWood);
        }
        if self.progress.gathered_stone
            && self.progress.gathered_wood
            && !self.progress.assembled_axe
            && within_reach(self.eye, WORKBENCH, ASSEMBLY_REACH)
        {
            return Some(Action::AssembleAxe);
        }
        None
    }

    pub fn interact(&mut self) -> bool {
        match self.nearby_action() {
            Some(Action::GatherStone) => self.progress.gathered_stone = true,
            Some(Action::GatherWood) => self.progress.gathered_wood = true,
            Some(Action::AssembleAxe) => self.progress.assembled_axe = true,
            None => return false,
        }
        true
    }
}

fn within_reach([x, _, z]: [f32; 3], [target_x, _, target_z]: [f32; 3], reach: f32) -> bool {
    (x - target_x).powi(2) + (z - target_z).powi(2) <= reach.powi(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assembly_requires_both_materials_and_the_workbench() {
        let mut game = Game::new(Progress::default());
        assert!(!game.interact());
        assert_eq!(game.progress.goal(), "FIND STONE AND WOOD");
        assert_eq!(game.progress.inventory(), "STONE 0/1  WOOD 0/1");

        game.eye = [STONE[0], EYE_HEIGHT, STONE[2]];
        assert!(game.interact());
        assert!(!game.interact());
        game.eye = [WORKBENCH[0], EYE_HEIGHT, WORKBENCH[2] + 1.2];
        assert!(!game.interact());
        game.eye = [WOOD[0], EYE_HEIGHT, WOOD[2]];
        assert!(game.interact());
        assert!(!game.interact());
        game.eye = [WORKBENCH[0], EYE_HEIGHT, WORKBENCH[2] + 1.2];
        assert_eq!(
            game.nearby_action().map(Action::label),
            Some("ASSEMBLE AXE")
        );
        assert!(game.interact());
        assert!(!game.interact());
        assert_eq!(game.progress.inventory(), "STONE AXE");
    }

    #[test]
    fn movement_follows_heading_and_stops_at_the_bench_and_world_edge() {
        let mut game = Game::new(Progress::default());
        game.look(TAU / 4.0, 2.0);
        assert_eq!(game.pitch, 1.25);
        game.walk([0.0, 1.0], 1.0);
        assert!((game.eye[0] - WALK_SPEED).abs() < 0.001);
        assert!((game.eye[2] - 5.5).abs() < 0.001);
        game.walk([0.0, 1.0], 10.0);
        assert_eq!(game.eye[0], WALK_LIMIT);

        game.yaw = 0.0;
        game.eye = [WORKBENCH[0], EYE_HEIGHT, WORKBENCH[2] + BENCH_RADIUS + 0.05];
        let before = game.eye;
        game.walk([0.0, 1.0], 0.04);
        assert_eq!(game.eye, before);
    }

    #[test]
    fn save_round_trips_and_rejects_impossible_progress() {
        let root =
            std::env::temp_dir().join(format!("rosenblatt-game-test-{}", std::process::id()));
        let path = root.join("progress.bin");
        fs::create_dir(&root).unwrap();
        let result = (|| -> io::Result<()> {
            assert_eq!(Progress::load(&path)?, Progress::default());
            let progress = Progress {
                gathered_stone: true,
                gathered_wood: true,
                assembled_axe: true,
            };
            progress.save(&path)?;
            assert_eq!(Progress::load(&path)?, progress);
            fs::write(&path, b"RBP1\x04")?;
            assert_eq!(
                Progress::load(&path).unwrap_err().kind(),
                io::ErrorKind::InvalidData
            );
            Ok(())
        })();
        fs::remove_dir_all(root).unwrap();
        result.unwrap();
    }
}
