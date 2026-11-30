//! Tests for `xplmwrap_menus`.
//!
//! Each test builds its own scratch menu as a submenu of the Plugins menu and removes it when the
//! test ends. (A menu with no parent is attached to the Plugins menu anyway, and destroying it
//! leaves its entry behind.) Nothing here clicks a menu item; the handler path is covered by using the
//! test bench's own Plugins menu by hand.

use std::ops::{Deref, DerefMut};

use xplm_oxide::prelude::*;

use super::cases;
use crate::harness::{TestCase, TestResult};

pub fn cases() -> Vec<TestCase> {
    cases!("menus":
        plugin_and_aircraft_menus_exist,
        scratch_menu_is_created,
        menu_name_with_nul_is_rejected,
        append_item_returns_sequential_indices,
        item_name_with_nul_is_rejected,
        item_check_state_round_trips,
        append_separator_and_enable_do_not_disturb_items,
        set_item_name_keeps_check_state,
        remove_item_shifts_later_items_down,
        remove_item_out_of_range_is_an_error,
        clear_all_items_empties_the_menu,
        menu_with_handler_is_created,
        append_item_with_command_returns_index,
        remove_item_after_separator_removes_the_right_item,
        remove_command_item_works,
    )
}

/// A scratch submenu of the Plugins menu. Dropping it destroys the menu and removes its entry.
struct ScratchMenu {
    // Fields drop in order: the menu is destroyed before its entry is removed.
    menu: Menu,
    _entry: PluginsMenuEntry,
}

/// An item in the Plugins menu that a scratch menu hangs from. Removed on drop.
struct PluginsMenuEntry {
    parent: MenuID,
    item: MenuItemIndex,
}

impl Drop for PluginsMenuEntry {
    fn drop(&mut self) {
        // The entry was appended last and nothing else was added since, so no other index shifts.
        remove_item_from(self.parent, self.item);
    }
}

impl Deref for ScratchMenu {
    type Target = Menu;

    fn deref(&self) -> &Menu {
        &self.menu
    }
}

impl DerefMut for ScratchMenu {
    fn deref_mut(&mut self) -> &mut Menu {
        &mut self.menu
    }
}

fn scratch_menu() -> Result<ScratchMenu, String> {
    scratch_menu_with(|name, parent, item| Menu::create(name, Some(parent), item))
}

fn scratch_menu_with(
    create: impl FnOnce(&str, MenuID, i32) -> Result<Menu, MenuCreateError>,
) -> Result<ScratchMenu, String> {
    let parent = get_plugin_menu_id().ok_or("no Plugins menu")?;
    let item = check_ok!(append_item_to(parent, "xplm-oxide test menu"));
    // If creation fails, dropping `entry` removes the item again.
    let entry = PluginsMenuEntry { parent, item };
    let menu = create("xplm-oxide test menu", parent, item.as_raw())
        .map_err(|err| format!("could not create scratch menu: {err}"))?;
    Ok(ScratchMenu {
        menu,
        _entry: entry,
    })
}

fn plugin_and_aircraft_menus_exist() -> TestResult {
    check!(get_plugin_menu_id().is_some(), "no Plugins menu");
    // The aircraft menu may legitimately be missing, so only check that asking is safe.
    let _ = get_aircraft_menu_id();
    Ok(())
}

fn scratch_menu_is_created() -> TestResult {
    let menu = scratch_menu()?;
    check!(
        !menu
            .id()
            .eq(&get_plugin_menu_id().ok_or("no Plugins menu")?),
        "scratch menu has the Plugins menu's ID"
    );
    Ok(())
}

fn menu_name_with_nul_is_rejected() -> TestResult {
    // A NUL in the name is rejected before X-Plane is called, so no menu or entry is created.
    let result = Menu::create("bad\0name", None, 0);
    check_eq!(result.err(), Some(MenuCreateError::NameContainsNul));
    Ok(())
}

fn append_item_returns_sequential_indices() -> TestResult {
    let mut menu = scratch_menu()?;
    let first = check_ok!(menu.append_item("first"));
    let second = check_ok!(menu.append_item("second"));
    let third = check_ok!(menu.append_item("third"));
    check_eq!(first.as_raw(), 0);
    check_eq!(second.as_raw(), 1);
    check_eq!(third.as_raw(), 2);
    Ok(())
}

fn item_name_with_nul_is_rejected() -> TestResult {
    let mut menu = scratch_menu()?;
    check_eq!(
        menu.append_item("bad\0name"),
        Err(MenuItemError::NameContainsNul)
    );
    let item = check_ok!(menu.append_item("ok"));
    check_eq!(
        menu.set_item_name(item, "bad\0name"),
        Err(MenuItemError::NameContainsNul)
    );
    Ok(())
}

fn item_check_state_round_trips() -> TestResult {
    let mut menu = scratch_menu()?;
    let item = check_ok!(menu.append_item("item"));
    check_eq!(menu.check_item_state(item), MenuItemChecked::NoCheck);
    menu.check_item(item, MenuItemChecked::Checked);
    check_eq!(menu.check_item_state(item), MenuItemChecked::Checked);
    menu.check_item(item, MenuItemChecked::Unchecked);
    check_eq!(menu.check_item_state(item), MenuItemChecked::Unchecked);
    menu.check_item(item, MenuItemChecked::NoCheck);
    check_eq!(menu.check_item_state(item), MenuItemChecked::NoCheck);
    Ok(())
}

fn append_separator_and_enable_do_not_disturb_items() -> TestResult {
    let mut menu = scratch_menu()?;
    let item = check_ok!(menu.append_item("item"));
    menu.check_item(item, MenuItemChecked::Checked);
    menu.enable_item(item, false);
    menu.enable_item(item, true);
    menu.append_separator();
    check_eq!(menu.check_item_state(item), MenuItemChecked::Checked);
    // The separator takes an index, so the next item comes after it.
    let next = check_ok!(menu.append_item("after separator"));
    check_eq!(next.as_raw(), 2);
    Ok(())
}

fn set_item_name_keeps_check_state() -> TestResult {
    let mut menu = scratch_menu()?;
    let item = check_ok!(menu.append_item("before"));
    menu.check_item(item, MenuItemChecked::Checked);
    check_ok!(menu.set_item_name(item, "after"));
    check_eq!(menu.check_item_state(item), MenuItemChecked::Checked);
    Ok(())
}

fn remove_item_shifts_later_items_down() -> TestResult {
    let mut menu = scratch_menu()?;
    let first = check_ok!(menu.append_item("first"));
    let second = check_ok!(menu.append_item("second"));
    menu.check_item(second, MenuItemChecked::Checked);
    check_ok!(menu.remove_item(first));
    // `second` is now at index 0 and keeps its check mark.
    check_eq!(
        menu.check_item_state(MenuItemIndex::from_raw(0)),
        MenuItemChecked::Checked
    );
    let appended = check_ok!(menu.append_item("third"));
    check_eq!(appended.as_raw(), 1);
    Ok(())
}

fn remove_item_out_of_range_is_an_error() -> TestResult {
    let mut menu = scratch_menu()?;
    let _ = check_ok!(menu.append_item("only"));
    check_eq!(
        menu.remove_item(MenuItemIndex::from_raw(5)),
        Err(MenuItemError::InvalidIndex(5))
    );
    check_eq!(
        menu.remove_item(MenuItemIndex::from_raw(-1)),
        Err(MenuItemError::InvalidIndex(-1))
    );
    Ok(())
}

fn clear_all_items_empties_the_menu() -> TestResult {
    let mut menu = scratch_menu()?;
    let _ = check_ok!(menu.append_item("a"));
    let _ = check_ok!(menu.append_item("b"));
    menu.clear_all_items();
    check_eq!(
        menu.remove_item(MenuItemIndex::from_raw(0)),
        Err(MenuItemError::InvalidIndex(0))
    );
    let first = check_ok!(menu.append_item("again"));
    check_eq!(first.as_raw(), 0);
    Ok(())
}

fn menu_with_handler_is_created() -> TestResult {
    // The handler doesn't need the plugin; this one does nothing.
    let mut menu = scratch_menu_with(|name, parent, item| {
        Menu::create_with_handler(name, Some(parent), item, |_| {})
    })?;
    let item = check_ok!(menu.append_item("item"));
    check_eq!(item.as_raw(), 0);
    Ok(())
}

fn append_item_with_command_returns_index() -> TestResult {
    let mut menu = scratch_menu()?;
    let command = check_ok!(Command::find("sim/operation/pause_toggle"));
    let item = check_ok!(menu.append_item_with_command("Pause (command item)", &command));
    check_eq!(item.as_raw(), 0);
    Ok(())
}

/// Separators take an X-Plane index; `remove_item` must use the same numbering. (It once counted
/// only regular items, so the last item after a separator was "out of range".)
fn remove_item_after_separator_removes_the_right_item() -> TestResult {
    let mut menu = scratch_menu()?;
    let first = check_ok!(menu.append_item("first"));
    menu.append_separator();
    let second = check_ok!(menu.append_item("second"));
    let third = check_ok!(menu.append_item("third"));
    check_eq!(third.as_raw(), 3);
    menu.check_item(first, MenuItemChecked::Checked);
    menu.check_item(second, MenuItemChecked::Unchecked);

    // The last row first: index 3, though it's only the third regular item.
    check_ok!(menu.remove_item(third));
    check_eq!(menu.check_item_state(second), MenuItemChecked::Unchecked);
    check_eq!(menu.check_item_state(first), MenuItemChecked::Checked);
    check_ok!(menu.remove_item(second));
    // Only `first` and the separator are left.
    check_eq!(
        menu.remove_item(second),
        Err(MenuItemError::InvalidIndex(2))
    );
    check_eq!(menu.check_item_state(first), MenuItemChecked::Checked);
    Ok(())
}

/// A command item takes an index like any other, and can be removed.
fn remove_command_item_works() -> TestResult {
    let mut menu = scratch_menu()?;
    let command = check_ok!(Command::find("sim/operation/pause_toggle"));
    let command_item = check_ok!(menu.append_item_with_command("Pause", &command));
    let item = check_ok!(menu.append_item("after the command item"));
    check_eq!(item.as_raw(), 1);
    menu.check_item(item, MenuItemChecked::Checked);

    check_ok!(menu.remove_item(command_item));
    check_eq!(
        menu.check_item_state(MenuItemIndex::from_raw(0)),
        MenuItemChecked::Checked
    );
    let appended = check_ok!(menu.append_item("appended"));
    check_eq!(appended.as_raw(), 1);
    Ok(())
}
