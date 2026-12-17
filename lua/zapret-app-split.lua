ZGUI_APP_STRATEGIES = ZGUI_APP_STRATEGIES or {}

local zgui_mode = "blacklist"
local zgui_tcp_routes = {}
local zgui_udp_routes = {}
local zgui_last_reload = 0
local zgui_last_miss_reload = 0
local zgui_routes_paths = {
    "../utils/app_routes.map",
    "utils/app_routes.map",
}

local function zgui_reload_routes(force)
    local now = os.time()
    if not force and (now - zgui_last_reload) < 1 then
        return
    end
    if force and (now - zgui_last_miss_reload) < 1 and (now - zgui_last_reload) < 1 then
        return
    end
    zgui_last_reload = now
    if force then
        zgui_last_miss_reload = now
    end

    local f = nil
    for _, p in ipairs(zgui_routes_paths) do
        f = io.open(p, "r")
        if f then
            break
        end
    end
    if not f then
        return
    end

    local new_mode = "blacklist"
    local new_tcp = {}
    local new_udp = {}

    for line in f:lines() do
        local key, val = line:match("^([^=]+)=(.+)$")
        if key and val then
            if key == "MODE" then
                new_mode = val
            else
                local proto, port_str = key:match("^([TU]):(%d+)$")
                if proto and port_str then
                    local port = tonumber(port_str)
                    if port then
                        if proto == "T" then
                            new_tcp[port] = val
                        else
                            new_udp[port] = val
                        end
                    end
                end
            end
        end
    end
    f:close()

    zgui_mode = new_mode
    zgui_tcp_routes = new_tcp
    zgui_udp_routes = new_udp
end

local function zgui_resolve_route(desync)
    if desync.track and desync.track.lua_state and desync.track.lua_state.zgui_route_resolved then
        return desync.track.lua_state.zgui_route_tag, desync.track.lua_state.zgui_route_mode
    end

    zgui_reload_routes(false)

    local dis = desync.dis
    local proto = nil
    local sport = nil
    if dis and dis.tcp then
        proto = "T"
        sport = desync.outgoing and dis.tcp.th_sport or dis.tcp.th_dport
    elseif dis and dis.udp then
        proto = "U"
        sport = desync.outgoing and dis.udp.uh_sport or dis.udp.uh_dport
    end

    local tag = nil
    if proto and sport then
        tag = (proto == "T") and zgui_tcp_routes[sport] or zgui_udp_routes[sport]
        if not tag then
            zgui_reload_routes(true)
            tag = (proto == "T") and zgui_tcp_routes[sport] or zgui_udp_routes[sport]
        end
    end

    if desync.track and desync.track.lua_state then
        desync.track.lua_state.zgui_route_resolved = true
        desync.track.lua_state.zgui_route_tag = tag
        desync.track.lua_state.zgui_route_mode = zgui_mode
    end

    return tag, zgui_mode
end

local function zgui_run_custom_steps(desync, steps)
    local verdict = VERDICT_PASS
    for idx, step in ipairs(steps) do
        local fn = _G[step.func]
        if fn then
            local instance = {
                func = step.func,
                func_n = idx,
                func_instance = "zgui_custom_" .. step.func .. "_" .. tostring(idx),
                arg = step.arg or {},
                payload_filter = step.payload_filter or "all",
                range = step.range or {
                    from = { mode = "n", pos = 1 },
                    to = { mode = "n", pos = 0 },
                },
            }
            if payload_match_filter(desync.l7payload, instance.payload_filter) then
                apply_execution_plan(desync, instance)
                apply_arg_prefix(desync)
                desync.arg.__prefix_applied = nil
                verdict = verdict_aggregate(verdict, fn(nil, desync))
            end
        end
    end
    return verdict
end

function app_split_guard(ctx, desync)
    if not ctx or not desync or not desync.dis then
        return VERDICT_PASS
    end
    local tag, mode = zgui_resolve_route(desync)

    if tag == "exclude" then
        execution_plan_cancel(ctx)
        return VERDICT_PASS
    end

    if mode == "whitelist" and (not tag or tag == "") then
        execution_plan_cancel(ctx)
        return VERDICT_PASS
    end

    if tag and tag:sub(1, 7) == "custom:" then
        local proto = (desync.dis and desync.dis.udp) and "udp" or "tcp"
        local strat_key = tag .. ":" .. proto
        local steps = ZGUI_APP_STRATEGIES[strat_key]
        execution_plan_cancel(ctx)
        if steps and #steps > 0 then
            return zgui_run_custom_steps(desync, steps)
        end
        return VERDICT_PASS
    end

    return VERDICT_PASS
end

function app_only_guard(ctx, desync)
    if not ctx or not desync or not desync.dis then
        return VERDICT_PASS
    end
    local expected = desync.arg and desync.arg.tag or ""
    local tag, _ = zgui_resolve_route(desync)

    if not tag or tag ~= expected then
        execution_plan_cancel(ctx)
        return VERDICT_PASS
    end

    return VERDICT_PASS
end
