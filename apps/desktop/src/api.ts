import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";

export type Json = null | boolean | number | string | Json[] | { [k: string]: Json };

export const call = <T,>(method: string, params: object = {}) => invoke<T>("call", { method, params });
export const openFile = (method: string, params: object = {}) => invoke<string>("open_file", { method, params });
export const showWindow = (name: "float" | "staff", user?: string) => invoke<void>("show_window", { name, user });
export const hideWindow = () => invoke<void>("hide_window");

/** Memuat data dan memuat ulang setiap kali Host memberi tahu ada perubahan. */
export function useData<T>(method: string, params: object = {}) {
  const [data, setData] = useState<T>();
  const [error, setError] = useState<string>();
  const key = JSON.stringify(params);
  const latest = useRef(0);
  const load = useCallback(async () => {
    const turn = ++latest.current;
    try {
      const value = await call<T>(method, JSON.parse(key));
      if (turn === latest.current) {
        setData(value);
        setError(undefined);
      }
    } catch (e) {
      if (turn === latest.current) setError(String(e));
    }
  }, [method, key]);
  useEffect(() => {
    void load();
    const off = listen("changed", () => void load());
    return () => {
      latest.current++;
      void off.then((f) => f());
    };
  }, [load]);
  return { data, error, reload: load };
}

export interface Session {
  employee_id: string;
  name: string;
  unit: string;
  role: "admin" | "staf";
  domain: "atasan" | "kantor" | "operasional";
}
export interface AppState {
  ready: boolean;
  mode: "demo" | "company" | null;
  session: Session | null;
  today: string;
  demo: { password: string; pin: string };
}
export interface Profile {
  id: string;
  name: string;
  unit: string;
  position: string;
}
export interface Employee extends Profile {
  work_type: "shift" | "kantor";
  supervisor_id: string | null;
  email: string;
  ptkp: string | null;
  base_wage: number;
  fixed_allowance: number;
  jkk_bps: number;
  weekly_capacity: number;
  skills: string[];
  leave_quota: number;
  active: boolean;
  source: string;
}
export interface Entry {
  employee_id: string;
  name: string;
  unit: string;
  date: string;
  shift: string | null;
  clock_in: string | null;
  clock_out: string | null;
  status: string;
  source: string | null;
  note: string | null;
  overtime_minutes: number;
}
export interface Leave {
  id: number;
  employee_id: string;
  kind: string;
  start: string;
  end: string;
  reason: string;
  status: string;
  decision_note: string | null;
  created_at: string;
}
export interface Ranked {
  employee_id: string;
  busy_hours: number;
  capacity_hours: number;
  avg_complexity: number;
  fit: number;
  score: number | null;
  rejection: string | null;
}
export interface Impact {
  tasks: { id: number; title: string; hours: number; due: string; best: Ranked | null }[];
  shifts: { date: string; name: string; staff_left: number; min_staff: number; short: boolean }[];
}
export interface Approval {
  id: number;
  tool: string;
  tier: string;
  title: string;
  reason: string;
  args: Record<string, any>;
  before: any;
  after: any;
  evidence: any;
  status: string;
  run_id: number | null;
  proposed_by: string;
  created_at: string;
  expires_at: string;
  decided_by: string | null;
  decided_at: string | null;
  decision_note: string | null;
}
export interface Run {
  id: number;
  kind: string;
  title: string;
  model: string;
  status: string;
  answer: { text: string; unverified?: string[] } | null;
  tokens_in: number;
  tokens_out: number;
  created_at: string;
  updated_at: string;
}
export interface Step {
  id: number;
  label: string;
  tool: string | null;
  tier: string | null;
  args: any;
  result: any;
  status: string;
  created_at: string;
}
export interface Task {
  id: number;
  title: string;
  description: string;
  owner_id: string;
  hours: number;
  complexity: number;
  required_skill: string | null;
  due: string;
  status: string;
  progress: string;
  completed_at: string | null;
}
export interface Transfer {
  id: number;
  task_id: number;
  from_id: string;
  to_id: string;
  handover: string;
  status: string;
  decline_reason: string | null;
  expires_at: string;
}
export interface Payslip {
  base_wage: number;
  fixed_allowance: number;
  overtime_minutes: number;
  overtime_pay: number;
  gross_pay: number;
  jht: number;
  jp: number;
  health: number;
  tax: number;
  other_deductions: number;
  total_deductions: number;
  net_pay: number;
  tax_final_period: boolean;
  employer_cost: number;
}
export interface Shift {
  id: number;
  name: string;
  unit: string;
  start: string;
  end: string;
  min_staff: number;
}
