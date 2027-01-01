# Dream once a night

`muninn dream` files new conversations, writes month summaries, looks for double pages and puts
away unused skills. These two files let Linux run it at 4:00 in the morning, or soon
after the computer starts when it was off. Nothing runs until you turn it on.

It asks a model only if `registry/model.toml` in your Muninn home names one, and then each night
can cost money, up to the daily limit in that file. Without one, it closes conversations and puts
away unused skills.

Look at the two paths in `muninn-dream.service` first. Then, as the user who owns the memory:

    mkdir -p ~/.config/systemd/user
    cp integrations/systemd/muninn-dream.* ~/.config/systemd/user/
    systemctl --user daemon-reload
    systemctl --user enable --now muninn-dream.timer

A computer where nobody is logged in at night also needs `loginctl enable-linger`.

    systemctl --user start muninn-dream       # try it now
    journalctl --user -u muninn-dream         # how it went
    systemctl --user disable --now muninn-dream.timer

What each dream did is in plain text in the folder `dreams` of each space. This shows it with the
facts it is about, and how to undo it:

    muninn dream log --people p_robin --clearance private

## NixOS

The same in the configuration, with the paths of your own system:

    systemd.user.services.muninn-dream = {
      environment.MUNINN_HOME = "%h/muninn";
      serviceConfig = {
        Type = "oneshot";
        ExecStart = "/path/to/muninn dream";
        SuccessExitStatus = 1;
        UMask = "0077";
      };
    };
    systemd.user.timers.muninn-dream = {
      wantedBy = [ "timers.target" ];
      timerConfig = { OnCalendar = "04:00"; Persistent = true; };
    };

If Muninn runs for Gate as its own user, use `systemd.services` and `systemd.timers` instead, set
`serviceConfig.User` to that user and `MUNINN_HOME` to its folder.
