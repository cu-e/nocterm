# 0171. Container watches recover once without waiting

Status: accepted

## Context

[ADR 0131](0131-one-container-watch-per-host-connection.md) shares one subscription
and both listings per host connection. An ended event stream waited ten seconds before
the service subscribed again and refreshed the lists. During that interval the panel
could still show the last successful listing.

## Decision

The watch may immediately reacquire a subscription after a stream ends. Reacquisition
subscribes before it reads the containers and images, so the full listing catches up
with changes missed while disconnected. After using this immediate retry, the watch
must publish the first listing and stay with that stream for one retry interval before
another immediate retry becomes available. A shorter stream or a failed listing uses
the ordinary retry delay. An explicit refresh can still end the wait.

## Alternatives

Reopening on every stream end can continuously run new processes and listings when
an engine cannot deliver events. Shortening the general delay would also make failed
listings more expensive on hosts that remain unavailable.

## Consequences

An isolated interruption can recover without an idle wait. Repeated short-lived
streams resume the existing ten-second cadence after the immediate attempt. All
windows sharing the host still share its subscription and lists.
