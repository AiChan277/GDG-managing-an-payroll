CREATE TABLE employee (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    unit TEXT NOT NULL,
    position TEXT NOT NULL,
    work_type TEXT NOT NULL CHECK (work_type IN ('shift','kantor')),
    supervisor_id TEXT REFERENCES employee(id),
    email TEXT NOT NULL,
    ptkp TEXT,
    base_wage INTEGER NOT NULL,
    fixed_allowance INTEGER NOT NULL,
    jkk_bps INTEGER NOT NULL,
    weekly_capacity REAL NOT NULL,
    skills TEXT NOT NULL,
    leave_quota INTEGER NOT NULL DEFAULT 12,
    active INTEGER NOT NULL DEFAULT 1,
    source TEXT NOT NULL DEFAULT 'aplikasi'
);
CREATE TABLE user_account (
    employee_id TEXT PRIMARY KEY REFERENCES employee(id),
    username TEXT NOT NULL UNIQUE,
    role TEXT NOT NULL CHECK (role IN ('admin','staf')),
    password_hash TEXT NOT NULL,
    pin_hash TEXT
);
CREATE TABLE shift (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    unit TEXT NOT NULL,
    start TEXT NOT NULL,
    end TEXT NOT NULL,
    min_staff INTEGER NOT NULL
);
CREATE TABLE shift_assignment (
    employee_id TEXT NOT NULL REFERENCES employee(id),
    date TEXT NOT NULL,
    shift_id INTEGER NOT NULL REFERENCES shift(id),
    PRIMARY KEY (employee_id, date)
);
CREATE INDEX shift_assignment_date ON shift_assignment (date);
CREATE TABLE attendance (
    employee_id TEXT NOT NULL REFERENCES employee(id),
    date TEXT NOT NULL,
    clock_in TEXT,
    clock_out TEXT,
    late INTEGER NOT NULL DEFAULT 0,
    source TEXT NOT NULL,
    note TEXT,
    PRIMARY KEY (employee_id, date)
);
CREATE INDEX attendance_date ON attendance (date);
CREATE TABLE attendance_request (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    employee_id TEXT NOT NULL REFERENCES employee(id),
    date TEXT NOT NULL,
    clock_in TEXT,
    clock_out TEXT,
    note TEXT NOT NULL,
    approval_id INTEGER,
    created_at TEXT NOT NULL
);
CREATE TABLE overtime (
    employee_id TEXT NOT NULL REFERENCES employee(id),
    date TEXT NOT NULL,
    minutes INTEGER NOT NULL,
    reason TEXT NOT NULL,
    PRIMARY KEY (employee_id, date)
);
CREATE TABLE holiday (date TEXT PRIMARY KEY, name TEXT NOT NULL);
CREATE TABLE leave_request (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    employee_id TEXT NOT NULL REFERENCES employee(id),
    kind TEXT NOT NULL CHECK (kind IN ('sakit','izin','cuti')),
    start TEXT NOT NULL,
    end TEXT NOT NULL,
    reason TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'menunggu',
    decided_by TEXT,
    decided_at TEXT,
    decision_note TEXT,
    created_at TEXT NOT NULL
);
CREATE TABLE task (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    title TEXT NOT NULL,
    description TEXT NOT NULL,
    owner_id TEXT NOT NULL REFERENCES employee(id),
    hours REAL NOT NULL,
    complexity INTEGER NOT NULL CHECK (complexity BETWEEN 1 AND 5),
    required_skill TEXT,
    support_skills TEXT NOT NULL DEFAULT '[]',
    due TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'aktif',
    progress TEXT NOT NULL DEFAULT '',
    completed_at TEXT
);
CREATE INDEX task_owner ON task (owner_id, status);
CREATE TABLE task_transfer (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    task_id INTEGER NOT NULL REFERENCES task(id),
    leave_id INTEGER REFERENCES leave_request(id),
    from_id TEXT NOT NULL,
    to_id TEXT NOT NULL,
    score REAL,
    handover TEXT NOT NULL,
    status TEXT NOT NULL,
    decline_reason TEXT,
    run_id INTEGER,
    created_at TEXT NOT NULL,
    expires_at TEXT NOT NULL,
    answered_at TEXT
);
CREATE TABLE payroll_period (
    period TEXT PRIMARY KEY,
    status TEXT NOT NULL,
    rules_version TEXT NOT NULL,
    locked_by TEXT,
    locked_at TEXT
);
CREATE TABLE payslip (
    period TEXT NOT NULL REFERENCES payroll_period(period),
    employee_id TEXT NOT NULL REFERENCES employee(id),
    data TEXT NOT NULL,
    PRIMARY KEY (period, employee_id)
);
CREATE TABLE agent_run (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    kind TEXT NOT NULL,
    title TEXT NOT NULL,
    user_id TEXT NOT NULL,
    model TEXT NOT NULL,
    status TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT '{}',
    answer TEXT,
    tokens_in INTEGER NOT NULL DEFAULT 0,
    tokens_out INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE TABLE agent_step (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    run_id INTEGER NOT NULL REFERENCES agent_run(id),
    label TEXT NOT NULL,
    tool TEXT,
    tier TEXT,
    args TEXT,
    result TEXT,
    status TEXT NOT NULL,
    approval_id INTEGER,
    created_at TEXT NOT NULL
);
CREATE INDEX agent_step_run ON agent_step (run_id);
CREATE TABLE outbox (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    approval_id INTEGER NOT NULL,
    employee_id TEXT NOT NULL,
    address TEXT NOT NULL,
    subject TEXT NOT NULL,
    body TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'antre',
    attempts INTEGER NOT NULL DEFAULT 0,
    next_try_at TEXT NOT NULL,
    error TEXT,
    sent_at TEXT,
    UNIQUE (approval_id, employee_id)
);
CREATE TABLE setting (key TEXT PRIMARY KEY, value TEXT NOT NULL);
