Fixed

- **qc allows a new && or ||.** An operator stays when its operands can differ in production. One whose swap cannot change a reachable outcome is still split into separate ifs.
