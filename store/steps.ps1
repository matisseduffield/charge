# What only this app has, for try.ps1. $theirs is the folder of the copy from GitHub, and $own the one that belongs to the package.

function First { }

# The settings of the copy from GitHub: no icon, so that the popup offers the menu.
function Before { Set-Content "$theirs\settings.json" '{"icon": false, "low_at": 30}' -NoNewline }

function OpenSettings {
    Check 'took over that there is no icon, so the popup has the menu' (Press 'Menu')
    Photo '3 menu'
    Check 'opens the settings' (Press 'Settings')
}

function Change {
    Check 'devices page' (Press 'Devices')
    Check 'a setting can be changed' (Press 'Always show the time left')
}

function After { Check 'and was kept' ((Get-Content "$theirs\settings.json" -Raw) -match '"time_left": ?true') }
