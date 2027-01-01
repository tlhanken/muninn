# Run the night once a day

`muninn night` files new conversations, writes month summaries, looks for double pages and puts
away unused skills. These two files let Linux run it at half past three, or soon after the
computer starts when it was off. Nothing runs until you turn it on.

It asks a model only if `registry/model.toml` in your Muninn home names one, and then each night
can cost money, up to the daily limit in that file. Without one, it closes conversations and puts
away unused skills.

Look at the two paths in `muninn-night.service` first. Then, as the user who owns the memory:

    mkdir -p ~/.config/systemd/user
    cp integrations/systemd/muninn-night.* ~/.config/systemd/user/
    systemctl --user daemon-reload
    systemctl --user enable --now muninn-night.timer

A computer where nobody is logged in at night also needs `loginctl enable-linger`.

    systemctl --user start muninn-night       # try it now
    journalctl --user -u muninn-night         # what it did
    systemctl --user disable --now muninn-night.timer

## NixOS

The same in the configuration, with the paths of your own system:

    systemd.user.services.muninn-night = {
      environment.MUNINN_HOME = "%h/muninn";
      serviceConfig = {
        Type = "oneshot";
        ExecStart = "/path/to/muninn night";
        SuccessExitStatus = 1;
        UMask = "0077";
      };
    };
    systemd.user.timers.muninn-night = {
      wantedBy = [ "timers.target" ];
      timerConfig = { OnCalendar = "03:30"; Persistent = true; };
    };

If Muninn runs for Gate as its own user, use `systemd.services` and `systemd.timers` instead, set
`serviceConfig.User` to that user and `MUNINN_HOME` to its folder.
