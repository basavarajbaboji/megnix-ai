use crate::planner::memory::TaskMemory;

pub struct TaskChain {
    pub queue: Vec<TaskMemory>,
}

pub fn next(chain: &mut TaskChain) -> Option<&mut TaskMemory> {
    chain.queue.first_mut()
}

pub fn complete(chain: &mut TaskChain) {
    if !chain.queue.is_empty() {
        chain.queue.remove(0);
    }
}
